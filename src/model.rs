//! The project and its file format, which is the same as in SoundPad for Android.
use crate::engine::*;
use crate::params::{defaults, spec};
use crate::theory::{self, Chord};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static NEXT: AtomicU32 = AtomicU32::new(1);

/// Times are in ticks, 96 to the beat; velocity is 1..127. On drum tracks the pitch is the pad number.
/// `id` only tells notes apart while the app runs.
#[derive(Clone, Debug)]
pub struct Note {
    pub start: i32,
    pub len: i32,
    pub pitch: i32,
    pub vel: i32,
    pub id: u32,
}
impl Note {
    pub fn new(start: i32, len: i32, pitch: i32, vel: i32) -> Note {
        Note { start, len, pitch, vel, id: NEXT.fetch_add(1, Relaxed) }
    }
    /// The same note elsewhere, as a note of its own.
    pub fn at(&self, start: i32) -> Note {
        Note::new(start, self.len, self.pitch, self.vel)
    }
    pub fn end(&self) -> i32 {
        self.start + self.len
    }
}
impl PartialEq for Note {
    fn eq(&self, o: &Note) -> bool {
        (self.start, self.len, self.pitch, self.vel) == (o.start, o.len, o.pitch, o.vel)
    }
}

/// A looped pattern. `lanes` holds recorded or drawn knob movements: one value per 16th step, NaN where nothing was recorded.
#[derive(Clone, Debug)]
pub struct Clip {
    pub len: i32,
    pub notes: Vec<Note>,
    pub lanes: BTreeMap<usize, Vec<f32>>,
}
impl Clip {
    pub fn new(len: i32, notes: Vec<Note>) -> Clip {
        Clip { len, notes, lanes: BTreeMap::new() }
    }
    pub fn steps(&self) -> usize {
        (self.len / STEP) as usize
    }
    pub fn lane(&mut self, id: usize) -> &mut Vec<f32> {
        let n = self.steps();
        self.lanes.entry(id).or_insert_with(|| vec![f32::NAN; n])
    }
    pub fn resize(&mut self, len: i32) {
        self.len = len;
        let n = self.steps();
        self.lanes.values_mut().for_each(|l| l.resize(n, f32::NAN));
    }
    /// Repeats the content to twice the length.
    pub fn double(&mut self) {
        let old = self.len;
        let more: Vec<Note> = self.notes.iter().filter(|n| n.start < old).map(|n| n.at(n.start + old)).collect();
        self.notes.extend(more);
        self.len = old * 2;
        self.lanes.values_mut().for_each(|l| l.extend_from_within(..));
    }
    pub fn note(&mut self, id: u32) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }
    /// Lowest and highest pitch.
    pub fn range(&self) -> Option<(i32, i32)> {
        Some((self.notes.iter().map(|n| n.pitch).min()?, self.notes.iter().map(|n| n.pitch).max()?))
    }
}

/// A clip placed on the timeline; `bar` and `bars` count whole bars.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub bar: i32,
    pub bars: i32,
    pub clip: usize,
}
impl Block {
    pub fn end(&self) -> i32 {
        self.bar + self.bars
    }
}

#[derive(Clone)]
pub struct Track {
    pub name: String,
    pub color: usize,
    pub v: [f32; NP],
    pub clips: [Option<Clip>; SCENES],
    pub samples: [Option<String>; PADS],
    pub blocks: Vec<Block>,
    pub preset: String,
    pub octave: i32,
    pub chords: bool,
}
impl Track {
    pub fn drum(&self) -> bool {
        self.v[p::T_TYPE] > 0.5
    }
}

#[derive(Clone)]
pub struct Project {
    pub name: String,
    pub bpm: f32,
    pub swing: f32,
    pub root: i32,
    pub scale: usize,
    pub lock: bool,
    pub quant: i32,
    pub song_mode: bool,
    pub looped: bool,
    pub loop_a: i32,
    pub loop_b: i32,
    pub tracks: Vec<Track>,
    /// Master, return A, return B.
    pub buses: Vec<[f32; NP]>,
    pub chords: Vec<Chord>,
}
impl Default for Project {
    fn default() -> Self {
        Project {
            name: "Untitled".into(),
            bpm: 124.0,
            swing: 0.0,
            root: 9,
            scale: 0,
            lock: true,
            quant: BAR,
            song_mode: false,
            looped: false,
            loop_a: 0,
            loop_b: 4,
            tracks: (0..TRACKS)
                .map(|i| Track {
                    name: format!("Track {}", i + 1),
                    color: i,
                    v: defaults(i),
                    clips: Default::default(),
                    samples: Default::default(),
                    blocks: vec![],
                    preset: String::new(),
                    octave: 4,
                    chords: false,
                })
                .collect(),
            buses: (MASTER..BUSES).map(defaults).collect(),
            chords: [0, 5, 2, 6].map(Chord::triad).to_vec(),
        }
    }
}

/// Four decimals, as Android writes them.
fn short(v: f32) -> f64 {
    (v * 10000.0 + 0.5).floor() as f64 / 10000.0
}
fn num(o: &Value, k: &str, or: f64) -> f64 {
    o.get(k).and_then(Value::as_f64).unwrap_or(or)
}
fn int(o: &Value, k: &str, or: i32) -> i32 {
    num(o, k, or as f64) as i32
}
fn flag(o: &Value, k: &str, or: bool) -> bool {
    o.get(k).and_then(Value::as_bool).unwrap_or(or)
}
fn text(o: &Value, k: &str, or: &str) -> String {
    o.get(k).and_then(Value::as_str).unwrap_or(or).to_string()
}
fn ints(o: Option<&Value>) -> Vec<i32> {
    o.and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as i32).collect()).unwrap_or_default()
}

impl Project {
    pub fn sc(&self) -> &'static theory::Scale {
        &theory::SCALES[self.scale]
    }
    pub fn v(&self, b: usize) -> &[f32; NP] {
        if b < TRACKS { &self.tracks[b].v } else { &self.buses[b - MASTER] }
    }
    pub fn v_mut(&mut self, b: usize) -> &mut [f32; NP] {
        if b < TRACKS { &mut self.tracks[b].v } else { &mut self.buses[b - MASTER] }
    }
    pub fn bus_name(&self, b: usize) -> &str {
        if b < TRACKS { &self.tracks[b].name } else { ["Master", "Return A", "Return B"][b - MASTER] }
    }
    /// First bar after everything on the timeline.
    pub fn song_bars(&self) -> i32 {
        self.tracks.iter().flat_map(|t| &t.blocks).map(Block::end).max().unwrap_or(0)
    }

    pub fn json(&self) -> String {
        let vals = |b: usize| {
            let (d, v) = (defaults(b), self.v(b));
            Value::Object((0..NP).filter(|&i| v[i] != d[i]).map(|i| (i.to_string(), json!(short(v[i])))).collect())
        };
        let tracks: Vec<Value> = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut clips = Map::new();
                for (s, c) in t.clips.iter().enumerate() {
                    let Some(c) = c else { continue };
                    let n: Vec<i32> = c.notes.iter().flat_map(|n| [n.start, n.len, n.pitch, n.vel]).collect();
                    let l: Map<String, Value> =
                        c.lanes.iter().map(|(k, f)| (k.to_string(), f.iter().map(|x| if x.is_nan() { Value::Null } else { json!(short(*x)) }).collect())).collect();
                    clips.insert(s.to_string(), json!({"len": c.len, "n": n, "l": l}));
                }
                let samples: Map<String, Value> = t.samples.iter().enumerate().filter_map(|(k, f)| Some((k.to_string(), json!(f.as_ref()?)))).collect();
                let blocks: Vec<i32> = t.blocks.iter().flat_map(|b| [b.bar, b.bars, b.clip as i32]).collect();
                json!({"name": t.name, "color": t.color, "preset": t.preset, "octave": t.octave, "chords": t.chords, "p": vals(i), "clips": clips, "samples": samples, "blocks": blocks})
            })
            .collect();
        let chords: Vec<[i32; 3]> = self.chords.iter().map(|c| [c.degree, c.kind as i32, c.inversion]).collect();
        json!({
            "v": 1, "name": self.name, "bpm": self.bpm as f64, "swing": self.swing as f64, "root": self.root, "scale": self.scale, "lock": self.lock, "quant": self.quant,
            "song": self.song_mode, "loop": self.looped, "loopA": self.loop_a, "loopB": self.loop_b, "chords": chords,
            "buses": (MASTER..BUSES).map(vals).collect::<Vec<_>>(), "tracks": tracks
        })
        .to_string()
    }

    /// Reads a saved project. Values outside their range are pulled back in, so a damaged file cannot harm the sound.
    pub fn parse(s: &str) -> Result<Project, String> {
        let o: Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
        let tracks = o.get("tracks").and_then(Value::as_array).ok_or("This is not a SoundPad project")?;
        let mut q = Project {
            name: text(&o, "name", "Untitled"),
            bpm: (num(&o, "bpm", 124.0) as f32).clamp(40.0, 240.0),
            swing: (num(&o, "swing", 0.0) as f32).clamp(0.0, 1.0),
            root: int(&o, "root", 0).clamp(0, 11),
            scale: int(&o, "scale", 0).clamp(0, theory::SCALES.len() as i32 - 1) as usize,
            lock: flag(&o, "lock", true),
            quant: int(&o, "quant", BAR).clamp(0, BAR * 8),
            song_mode: flag(&o, "song", false),
            looped: flag(&o, "loop", false),
            loop_a: int(&o, "loopA", 0).clamp(0, 9999),
            ..Project::default()
        };
        q.loop_b = int(&o, "loopB", 4).clamp(q.loop_a + 1, 10000);
        if let Some(a) = o.get("chords").and_then(Value::as_array).filter(|a| !a.is_empty()) {
            q.chords = a
                .iter()
                .map(|c| {
                    let c = ints(Some(c));
                    let at = |i: usize| c.get(i).copied().unwrap_or(0);
                    Chord { degree: at(0).clamp(-70, 70), kind: at(1).clamp(0, theory::CHORDS.len() as i32 - 1) as usize, inversion: at(2).clamp(0, 9) }
                })
                .collect();
        }
        let vals = |q: &mut Project, b: usize, o: Option<&Value>| {
            let Some(o) = o.and_then(Value::as_object) else { return };
            let mut ids: Vec<(usize, f32)> = o.iter().filter_map(|(k, v)| Some((k.parse().ok().filter(|i| *i < NP)?, v.as_f64()? as f32))).collect();
            // what a slot or pad holds comes first, because it decides the range of the rest
            ids.sort_by_key(|(i, _)| !((*i >= p::DRUM && (i - p::DRUM) % 10 == 0) || ((p::FX..p::FX + 40).contains(i) && (i - p::FX) % 10 == 0)));
            for (i, x) in ids {
                if x.is_finite() {
                    let v = q.v_mut(b);
                    v[i] = spec(b, i, v).fit(x);
                }
            }
        };
        for (i, b) in o.get("buses").and_then(Value::as_array).into_iter().flatten().take(3).enumerate() {
            vals(&mut q, MASTER + i, Some(b));
        }
        for (i, o) in tracks.iter().take(TRACKS).enumerate() {
            vals(&mut q, i, o.get("p"));
            let t = &mut q.tracks[i];
            t.name = text(o, "name", &t.name);
            t.color = int(o, "color", i as i32).clamp(0, 15) as usize;
            t.preset = text(o, "preset", "");
            t.octave = int(o, "octave", 4).clamp(0, 8);
            t.chords = flag(o, "chords", false);
            for (k, c) in o.get("clips").and_then(Value::as_object).into_iter().flatten() {
                let Some(s) = k.parse::<usize>().ok().filter(|s| *s < SCENES) else { continue };
                let mut cl = Clip::new(int(c, "len", BAR).clamp(STEP, BAR * 16) / STEP * STEP, vec![]);
                let n = ints(c.get("n"));
                cl.notes = n.chunks_exact(4).map(|n| Note::new(n[0].clamp(0, 1 << 20), n[1].clamp(1, 1 << 20), n[2].clamp(0, 127), n[3].clamp(1, 127))).collect();
                for (id, a) in c.get("l").and_then(Value::as_object).into_iter().flatten() {
                    let (Some(id), Some(a)) = (id.parse::<usize>().ok().filter(|i| *i < NP), a.as_array()) else { continue };
                    cl.lanes.insert(id, (0..cl.steps()).map(|x| a.get(x).and_then(Value::as_f64).map_or(f32::NAN, |x| x as f32)).collect());
                }
                t.clips[s] = Some(cl);
            }
            for (k, f) in o.get("samples").and_then(Value::as_object).into_iter().flatten() {
                if let (Some(k), Some(f)) = (k.parse::<usize>().ok().filter(|k| *k < PADS), f.as_str()) {
                    t.samples[k] = Some(f.to_string());
                }
            }
            let b = ints(o.get("blocks"));
            t.blocks = b.chunks_exact(3).map(|b| Block { bar: b[0].clamp(0, 9999), bars: b[1].clamp(1, 9999), clip: b[2].clamp(0, SCENES as i32 - 1) as usize }).collect();
        }
        Ok(q)
    }
}
