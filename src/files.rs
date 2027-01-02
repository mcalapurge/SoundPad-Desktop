//! Everything on disk: settings, WAV files, the player's samples, project bundles and exports.
use crate::engine::{BAR, Cmd, Engine, MASTER, PADS, SR, Sample, TRACKS};
use crate::model::Project;
use crate::params::round;
use crate::studio::load_all;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub type Res<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Where the app keeps its own files and where exports go.
#[derive(Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub music: PathBuf,
}
impl Paths {
    pub fn at(home: impl Into<PathBuf>) -> Paths {
        let home = home.into();
        Paths { music: home.join("Music"), home }
    }
    pub fn usual() -> Paths {
        if let Some(h) = std::env::var_os("SOUNDPAD_HOME") {
            return Paths::at(h);
        }
        let home = dirs::data_dir().unwrap_or_else(|| ".".into()).join("SoundPad");
        let music = dirs::audio_dir().or_else(dirs::home_dir).unwrap_or_else(|| home.clone()).join("SoundPad");
        Paths { home, music }
    }
}
/// SteamOS, on a Steam Deck or another handheld.
pub fn steamos() -> bool {
    cfg!(target_os = "linux") && std::fs::read_to_string("/etc/os-release").is_ok_and(|s| os_id(&s) == "steamos")
}
/// The ID in an os-release file, which may be in quotes.
pub fn os_id(release: &str) -> &str {
    release.lines().find_map(|l| l.trim().strip_prefix("ID=")).unwrap_or("").trim_matches(['"', '\''])
}
/// The Gaming Mode of SteamOS shows one window only, so file windows of the system would stay hidden.
pub fn gaming_mode() -> bool {
    cfg!(target_os = "linux") && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("gamescope"))
}
/// A file in this folder that does not exist yet.
pub fn unused(dir: &Path, name: &str) -> PathBuf {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    (1..).map(|i| dir.join(if i == 1 { name.to_string() } else { format!("{stem} {i}.{end}") })).find(|f| !f.exists()).unwrap()
}
/// Makes an empty file under a name nobody else has, even when another SoundPad asks for the same one at this moment.
/// So two exports in the same second never share a file, and cancelling one never removes the other.
pub fn reserve(dir: &Path, name: &str) -> Res<PathBuf> {
    loop {
        let f = unused(dir, name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(_) => return Ok(f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(err(e)),
        }
    }
}
/// Writes next to the old file first, so a crash never leaves half a file.
pub fn write_safe(f: &Path, data: &[u8]) -> Res<()> {
    let mut tmp = temporary(f)?;
    tmp.write_all(data).map_err(err)?;
    tmp.persist(f).map(|_| ()).map_err(err)
}
fn temporary(f: &Path) -> Res<tempfile::NamedTempFile> {
    tempfile::NamedTempFile::new_in(f.parent().unwrap_or(Path::new("."))).map_err(err)
}
/// Letters, digits, spaces, _ and - only, as on Android.
pub fn clean(s: &str, max: usize, or: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || " _-".contains(*c)).collect();
    let t: String = t.trim().chars().take(max).collect();
    if t.is_empty() { or.into() } else { t }
}

/// Settings that belong to the device, not to a project.
pub struct Prefs {
    file: PathBuf,
    m: Map<String, Value>,
}
impl Prefs {
    pub fn open(file: PathBuf) -> Prefs {
        let m = fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Prefs { file, m }
    }
    pub fn int(&self, k: &str, or: i32) -> i32 {
        self.m.get(k).and_then(Value::as_i64).map_or(or, |v| v as i32)
    }
    pub fn flag(&self, k: &str, or: bool) -> bool {
        self.m.get(k).and_then(Value::as_bool).unwrap_or(or)
    }
    pub fn set(&mut self, k: &str, v: impl Into<Value>) {
        self.m.insert(k.into(), v.into());
        self.save();
    }
    pub fn set_many(&mut self, all: impl Iterator<Item = (String, i32)>) {
        self.m.extend(all.map(|(k, v)| (k, v.into())));
        self.save();
    }
    fn save(&self) {
        // losing a setting is not worth interrupting the music for
        let _ = write_safe(&self.file, Value::Object(self.m.clone()).to_string().as_bytes());
    }
}

// ---- WAV: 24-bit stereo ----
pub struct Pcm {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub rate: u32,
}
fn header(frames: usize, rate: u32) -> Vec<u8> {
    let n = (frames * 6) as u32;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF");
    h.extend((36 + n).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend([1, 0, 2, 0]);
    h.extend(rate.to_le_bytes());
    h.extend((rate * 6).to_le_bytes());
    h.extend([6, 0, 24, 0]);
    h.extend(b"data");
    h.extend(n.to_le_bytes());
    h
}
fn pack(f: &[f32], out: &mut Vec<u8>) {
    for x in f {
        out.extend(&round(x.clamp(-1.0, 1.0) * 8388607.0).to_le_bytes()[..3]);
    }
}
pub fn write_wav(f: &Path, p: &Pcm) -> Res<()> {
    let mut b = header(p.l.len(), p.rate);
    for (l, r) in p.l.iter().zip(&p.r) {
        pack(&[*l, *r], &mut b);
    }
    fs::write(f, b).map_err(err)
}
/// Rates a real recording can have; a sample with another one is damaged.
const RATES: std::ops::RangeInclusive<u32> = 1000..=768_000;
/// Reads only what [`write_wav`] and the Android app write.
fn wav_rate(b: &[u8]) -> Res<u32> {
    if b.len() < 50 || &b[..4] != b"RIFF" || b[22] != 2 || b[34] != 24 {
        return Err("Not a SoundPad sample".into());
    }
    let rate = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
    if !RATES.contains(&rate) {
        return Err("This sample is damaged".into());
    }
    Ok(rate)
}
pub fn read_wav(b: &[u8]) -> Res<Pcm> {
    let rate = wav_rate(b)?;
    let s = |c: &[u8]| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8388608.0;
    let (l, r) = b[44..].chunks_exact(6).map(|c| (s(&c[..3]), s(&c[3..]))).unzip();
    Ok(Pcm { l, r, rate })
}

/// The player's own sounds: copied into the app's folder as WAV.
#[derive(Clone)]
pub struct Samples {
    dir: PathBuf,
    cache: Arc<Mutex<HashMap<String, Arc<Sample>>>>,
    /// Held while a new sample gets its name, so that two imports never write to the same file.
    naming: Arc<Mutex<()>>,
}
impl Samples {
    pub fn new(dir: PathBuf) -> Samples {
        let _ = fs::create_dir_all(&dir);
        Samples { dir, cache: Arc::default(), naming: Arc::default() }
    }
    pub fn names(&self) -> Vec<String> {
        let mut n: Vec<String> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".wav") && !n.starts_with('.'))
            .collect();
        n.sort();
        n
    }
    /// Only the last part of a name counts, so a project can never point outside the folder.
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name.rsplit(['/', '\\']).next().unwrap_or("").replace(':', ""))
    }
    pub fn get(&self, name: &str) -> Option<Arc<Sample>> {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = c.get(name) {
            return Some(s.clone());
        }
        let p = read_wav(&fs::read(self.path(name)).ok()?).ok()?;
        let (mut l, mut r) = (p.l, p.r);
        l.push(0.0);
        r.push(0.0);
        let s = Arc::new(Sample { l, r, rate: p.rate as f32 / SR as f32 });
        c.insert(name.into(), s.clone());
        Some(s)
    }
    fn free_name(&self, title: &str) -> String {
        (1..).map(|k| if k == 1 { format!("{title}.wav") } else { format!("{title} {k}.wav") }).find(|n| !self.path(n).exists()).unwrap_or_default()
    }
    /// Decodes an audio file (up to 30 seconds) and returns the name it was stored under.
    pub fn import(&self, f: &Path) -> Res<String> {
        let title = clean(&f.file_stem().unwrap_or_default().to_string_lossy(), 28, "Sample");
        let p = decode(f)?;
        let _one = self.naming.lock().unwrap_or_else(|e| e.into_inner());
        let name = self.free_name(&title);
        write_wav(&self.path(&name), &p)?;
        Ok(name)
    }
    /// Stores a sample that came with a project. One that is already here is used as it is.
    fn adopt(&self, name: &str, data: tempfile::NamedTempFile) -> Res<String> {
        let title = clean(name.trim_end_matches(".wav"), 40, "Sample");
        let same = |n: &String| -> bool {
            let Ok(mut existing) = fs::File::open(self.path(n)) else { return false };
            let Ok(mut staged) = data.reopen() else { return false };
            let mut left = [0; 16384];
            let mut right = [0; 16384];
            while let Ok(n) = staged.read(&mut left) {
                if n == 0 {
                    return matches!(existing.read(&mut right), Ok(0));
                }
                if existing.read_exact(&mut right[..n]).is_err() || left[..n] != right[..n] {
                    return false;
                }
            }
            false
        };
        let _one = self.naming.lock().unwrap_or_else(|e| e.into_inner());
        let first = format!("{title}.wav");
        if same(&first) {
            return Ok(first);
        }
        if let Some(n) = self.names().into_iter().find(|n| n.starts_with(&title) && same(n)) {
            return Ok(n);
        }
        let n = self.free_name(&title);
        data.persist_noclobber(self.path(&n)).map_err(err)?;
        Ok(n)
    }
}
fn decode(f: &Path) -> Res<Pcm> {
    use symphonia::core::{audio::SampleBuffer, codecs::CODEC_TYPE_NULL, errors::Error, io::MediaSourceStream};
    let src = MediaSourceStream::new(Box::new(fs::File::open(f).map_err(err)?), Default::default());
    let mut hint = symphonia::core::probe::Hint::new();
    if let Some(x) = f.extension().and_then(|x| x.to_str()) {
        hint.with_extension(x);
    }
    let bad = |_| "this kind of file is not supported".to_string();
    let mut file = symphonia::default::get_probe().format(&hint, src, &Default::default(), &Default::default()).map_err(bad)?.format;
    let t = file.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()).ok_or("no audio in this file")?;
    let id = t.id;
    let mut dec = symphonia::default::get_codecs().make(&t.codec_params, &Default::default()).map_err(bad)?;
    let mut p = Pcm { l: vec![], r: vec![], rate: t.codec_params.sample_rate.unwrap_or(SR as u32) };
    while p.l.len() < p.rate as usize * 30 {
        let k = match file.next_packet() {
            Ok(k) => k,
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(_) if !p.l.is_empty() => break,
            Err(e) => return Err(err(e)),
        };
        if k.track_id() != id {
            continue;
        }
        match dec.decode(&k) {
            Ok(b) => {
                let (n, sp) = (b.capacity() as u64, *b.spec());
                let ch = sp.channels.count().max(1);
                p.rate = sp.rate;
                let mut s = SampleBuffer::<f32>::new(n, sp);
                s.copy_interleaved_ref(b);
                for x in s.samples().chunks_exact(ch) {
                    p.l.push(x[0]);
                    p.r.push(x[(ch > 1) as usize]);
                }
            }
            Err(Error::DecodeError(_)) => {} // one damaged packet is skipped
            Err(e) => return Err(err(e)),
        }
    }
    let n = p.l.len().min(p.rate as usize * 30);
    p.l.truncate(n);
    p.r.truncate(n);
    if n == 0 { Err("this file is empty".into()) } else { Ok(p) }
}

// ---- bundles: a project with its samples in one file, for moving between devices ----
pub const BUNDLE: &str = "soundpad";
const MAX_PROJECT: u64 = 64 << 20;
const MAX_SAMPLE: u64 = 128 << 20;

pub fn write_bundle(f: &Path, p: &Project, s: &Samples) -> Res<()> {
    let mut tmp = temporary(f)?;
    {
        let mut z = zip::ZipWriter::new(BufWriter::new(&mut tmp));
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("project.json", o).map_err(err)?;
        let mut remaining = MAX_TOTAL;
        remaining -= bounded(p.json().as_bytes(), &mut z, MAX_PROJECT)?;
        let mut names: Vec<&String> = p.tracks.iter().flat_map(|t| t.samples.iter().flatten()).collect();
        names.sort();
        names.dedup();
        for n in names {
            // without it the project would play something else, or nothing, on the other device
            if !valid_name(n) {
                return Err("Invalid sample name".into());
            }
            let sample = fs::File::open(s.path(n)).map_err(|_| format!("the sample {} is missing", n.trim_end_matches(".wav")))?;
            z.start_file(format!("samples/{n}"), o).map_err(err)?;
            remaining -= bounded(sample, &mut z, remaining.min(MAX_SAMPLE))?;
        }
        z.finish().map_err(err)?.flush().map_err(err)?;
    }
    tmp.persist(f).map(|_| ()).map_err(err)
}
const MAX_TOTAL: u64 = 256 << 20;

fn valid_name(n: &str) -> bool {
    n.ends_with(".wav") && !n.contains(['/', '\\', ':']) && !n.chars().any(char::is_control)
}
fn bounded(input: impl Read, out: &mut impl Write, limit: u64) -> Res<u64> {
    let n = io::copy(&mut input.take(limit + 1), out).map_err(err)?;
    if n > limit {
        return Err("Project too large".into());
    }
    Ok(n)
}
fn project(input: impl Read, remaining: &mut u64) -> Res<Project> {
    let mut bytes = Vec::new();
    *remaining -= bounded(input, &mut bytes, MAX_PROJECT.min(*remaining))?;
    let p = Project::parse(std::str::from_utf8(&bytes).map_err(err)?)?;
    if p.tracks.iter().flat_map(|t| t.samples.iter().flatten()).any(|n| !valid_name(n)) {
        return Err("Invalid sample name".into());
    }
    Ok(p)
}
/// Validate the entire bundle before publishing any samples to the library.
pub fn read_bundle(f: &Path, s: &Samples) -> Res<Project> {
    use std::io::Seek;
    let mut file = fs::File::open(f).map_err(err)?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).map_err(err)?;
    file.rewind().map_err(err)?;
    let mut remaining = MAX_TOTAL;
    if &magic != b"PK" {
        return project(file, &mut remaining);
    }
    let mut z = zip::ZipArchive::new(file).map_err(err)?;
    if z.len() > TRACKS * PADS + 2 {
        return Err("Too many project entries".into());
    }
    let mut p = project(z.by_name("project.json").map_err(err)?, &mut remaining)?;
    let mut staged = Vec::new();
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(err)?;
        let name = e.name().map_err(err)?;
        if name == "project.json" || (name == "samples/" && e.size() == 0) {
            continue;
        }
        let n = name.strip_prefix("samples/").filter(|n| valid_name(n)).ok_or("Invalid project entry")?.to_string();
        if staged.len() >= TRACKS * PADS {
            return Err("Too many samples".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&s.dir).map_err(err)?;
        remaining -= bounded(e, &mut tmp, MAX_SAMPLE.min(remaining))?;
        let mut header = [0; 50];
        tmp.reopen().and_then(|mut f| f.read_exact(&mut header)).map_err(err)?;
        wav_rate(&header)?;
        staged.push((n, tmp));
    }
    let mut names = HashMap::new();
    for (n, tmp) in staged {
        names.insert(n.clone(), s.adopt(&n, tmp)?);
    }
    for x in p.tracks.iter_mut().flat_map(|t| t.samples.iter_mut().flatten()) {
        if let Some(n) = names.get(x) {
            x.clone_from(n);
        }
    }
    Ok(p)
}

#[test]
fn rejects_overflow_instead_of_truncating() {
    assert_eq!(bounded(&b"abc"[..], &mut io::sink(), 3), Ok(3));
    assert!(bounded(&b"abcd"[..], &mut io::sink(), 3).is_err());
}

/// Renders a project faster than real time with an engine of its own, so playing can go on meanwhile.
#[derive(Default)]
pub struct Progress {
    pub part: Mutex<f32>,
    pub cancelled: AtomicBool,
}
pub struct Export {
    pub p: Project,
    pub samples: Samples,
    pub dir: PathBuf,
    /// The clip of each track, used when the timeline is empty.
    pub slots: [usize; TRACKS],
    pub progress: Arc<Progress>,
}
impl Export {
    /// Bars to render: the whole timeline, or the chosen clips until the longest has gone round, at least 8 bars.
    fn bars(&self) -> i32 {
        match self.p.song_bars() {
            0 => (0..TRACKS).filter_map(|t| Some(self.clip(t)?.len / BAR)).max().unwrap_or(0).max(8),
            n => n,
        }
    }
    fn clip(&self, t: usize) -> Option<&crate::model::Clip> {
        self.p.tracks[t].clips[self.slots[t]].as_ref()
    }
    /// Returns the names of the files.
    pub fn run(&self, stems: bool) -> Res<Vec<String>> {
        fs::create_dir_all(&self.dir).map_err(err)?;
        let first = format!("{} {}.wav", clean(&self.p.name, 60, "SoundPad"), chrono::Local::now().format("%Y-%m-%d %H%M%S"));
        let base = reserve(&self.dir, &first)?.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let song = self.p.song_bars() > 0;
        let used = |t: &usize| if song { !self.p.tracks[*t].blocks.is_empty() } else { self.clip(*t).is_some() };
        let mut jobs = vec![None];
        if stems {
            jobs.extend((0..TRACKS).filter(used).map(Some));
        }
        let n = jobs.len();
        let mut out = vec![];
        for (i, t) in jobs.into_iter().enumerate() {
            let name = match t {
                None => format!("{base}.wav"),
                Some(t) => format!("{base} - {} {}.wav", t + 1, clean(&self.p.tracks[t].name, 40, "Track")),
            };
            let f = self.dir.join(&name);
            let r = self.one(&f, t, song, i, n);
            if r.is_err() || self.progress.cancelled.load(Relaxed) {
                let _ = fs::remove_file(&f);
                return r.map(|_| out);
            }
            out.push(name);
        }
        Ok(out)
    }
    fn one(&self, f: &Path, stem: Option<usize>, song: bool, job: usize, jobs: usize) -> Res<()> {
        let (mut e, mut core) = Engine::new();
        load_all(&mut e, &self.p, &self.samples, false);
        e.sh.bpm.set(self.p.bpm);
        e.sh.swing.set(self.p.swing);
        e.sh.song_mode.store(song, Relaxed);
        e.sh.quant.store(0, Relaxed);
        e.sh.stem.store(stem.map_or(-1, |t| t as i32), Relaxed);
        e.sh.scope_of.store(MASTER as i32, Relaxed);
        let mut b = vec![0f32; 2048];
        for _ in 0..24 {
            core.render(&mut b); // levels settle before the first note
        }
        if !song {
            for t in 0..TRACKS {
                e.send(Cmd::Launch(t, self.clip(t).map(|_| self.slots[t])));
            }
        }
        e.send(Cmd::Play(0));
        let body = (self.bars() as f64 * 4.0 * 60.0 / self.p.bpm as f64 * SR as f64) as usize;
        let total = body + SR * 4;
        let mut w = BufWriter::new(fs::File::create(f).map_err(err)?);
        w.write_all(&header(total, SR as u32)).map_err(err)?;
        let (mut done, mut stopped, mut o) = (0, song, vec![]);
        while done < total && !self.progress.cancelled.load(Relaxed) {
            if !stopped && done >= body {
                e.send(Cmd::Stop);
                stopped = true;
            }
            let n = 1024.min(if stopped { total } else { body } - done);
            core.render(&mut b[..n * 2]);
            o.clear();
            pack(&b[..n * 2], &mut o);
            w.write_all(&o).map_err(err)?;
            done += n;
            *self.progress.part.lock().unwrap_or_else(|e| e.into_inner()) = (job as f32 + done as f32 / total as f32) / jobs as f32;
        }
        w.flush().map_err(err)
    }
}
