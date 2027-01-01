//! The open project together with its engine. Every change goes through here, so sound, undo and saving stay in step.
use crate::audio::{Output, SharedCore};
use crate::engine::{self, BAR, BUSES, Cmd, Engine, Lane, MASTER, NP, PADS, SCENES, SLOTS, STEP, TRACKS, p};
use crate::files::{self, Export, Paths, Prefs, Progress, Samples};
use crate::model::{Clip, Note, Project, Track};
use crate::params::{self, Spec, round};
use crate::presets;
use crate::theory::{self, Chord};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What the engine reports to the screen once per frame.
pub struct Live {
    pub pos: f32,
    pub playing: bool,
    pub load: f32,
    pub dropouts: u32,
    pub reduction: f32,
    pub voices: i32,
    pub slot: [i32; TRACKS],
    pub queued: [i32; TRACKS],
    pub clip_pos: [f32; TRACKS],
    pub peak: [[f32; 2]; BUSES],
    /// Pads of the selected track.
    pub flash: [f32; PADS],
    pub fx: [f32; SLOTS],
    pub values: [f32; NP],
    pub auto: [bool; NP],
    pub scope: [f32; 1024],
}
impl Live {
    pub fn top(&self, b: usize) -> f32 {
        self.peak[b][0].max(self.peak[b][1])
    }
}

/// What background work does when it is ready.
type Job = Box<dyn FnOnce(&mut Studio) + Send>;

pub struct Studio {
    pub prefs: Prefs,
    pub samples: Samples,
    pub paths: Paths,
    pub p: Project,
    e: Engine,
    core: SharedCore,
    pub out: Output,
    sound: bool,
    pub live: Live,
    /// Selected bus (track, master or return).
    pub bus: usize,
    pub track: usize,
    /// The selected clip of each track.
    pub slot: [usize; TRACKS],
    pub pad: usize,
    pub rec: bool,
    pub message: String,
    message_at: u64,
    pub changed: bool,
    pub busy: Option<Arc<Progress>>,
    /// Increases whenever something other than a value changed, so pages know to lay themselves out again.
    pub version: u32,
    undo: Vec<String>,
    redo: Vec<String>,
    last_tag: String,
    last_at: u64,
    rec_last: Option<(usize, usize, usize)>,
    late: BTreeSet<(usize, usize)>,
    pub song_start: i32,
    watch_master: bool,
    pub previewing: bool,
    down: HashMap<u64, (usize, Vec<i32>)>,
    blips: Vec<(u64, usize, Vec<i32>)>,
    start: Instant,
    now: u64,
    retry_at: u64,
    save_at: u64,
    seen_bus: usize,
    was_playing: bool,
    jobs: (Sender<Job>, Receiver<Job>),
}

fn engine_clip(c: &Clip) -> Arc<engine::Clip> {
    Arc::new(engine::Clip {
        len: c.len,
        notes: c.notes.iter().map(|n| engine::Note { start: n.start, len: n.len, pitch: n.pitch, vel: n.vel as f32 / 127.0 }).collect(),
        lanes: c.lanes.iter().map(|(k, v)| Lane { param: *k, v: v.clone() }).collect(),
    })
}
fn send_clip(e: &mut Engine, t: usize, s: usize, c: Option<&Clip>) {
    e.send(Cmd::Clip(t, s, c.map(engine_clip)));
}
fn send_song(e: &mut Engine, p: &Project, looped: bool) {
    let b = std::array::from_fn(|t| {
        let t = &p.tracks[t];
        t.blocks.iter().filter(|b| t.clips[b.clip].is_some()).map(|b| engine::Block { start: b.bar * BAR, len: b.bars * BAR, clip: b.clip }).collect()
    });
    e.send(Cmd::Song(Arc::new(engine::Song { b, end: p.song_bars() * BAR, loop_a: p.loop_a * BAR, loop_b: p.loop_b * BAR, looped: looped && p.looped })));
}
/// Sends a whole project to an engine.
pub fn load_all(e: &mut Engine, p: &Project, s: &Samples, looped: bool) {
    for b in 0..BUSES {
        e.set_all(b, p.v(b));
    }
    for (t, x) in p.tracks.iter().enumerate() {
        for (i, c) in x.clips.iter().enumerate() {
            send_clip(e, t, i, c.as_ref());
        }
        for (i, n) in x.samples.iter().enumerate() {
            e.send(Cmd::Sample(t, i, n.as_ref().and_then(|n| s.get(n))));
        }
    }
    send_song(e, p, looped);
}

impl Studio {
    /// `sound` false leaves the computer's output alone; [`Studio::pump`] then moves the engine along.
    pub fn new(paths: Paths, sound: bool) -> Studio {
        let _ = std::fs::create_dir_all(paths.home.join("projects"));
        let (e, core) = Engine::new();
        let mut s = Studio {
            prefs: Prefs::open(paths.home.join("prefs.json")),
            samples: Samples::new(paths.home.join("samples")),
            p: Project::default(),
            e,
            core: Arc::new(Mutex::new(core)),
            out: Output::default(),
            sound,
            live: Live {
                pos: 0.0,
                playing: false,
                load: 0.0,
                dropouts: 0,
                reduction: 0.0,
                voices: 0,
                slot: [-1; TRACKS],
                queued: [-2; TRACKS],
                clip_pos: [0.0; TRACKS],
                peak: [[0.0; 2]; BUSES],
                flash: [0.0; PADS],
                fx: [0.0; SLOTS],
                values: [0.0; NP],
                auto: [false; NP],
                scope: [0.0; 1024],
            },
            bus: 0,
            track: 0,
            slot: [0; TRACKS],
            pad: 0,
            rec: false,
            message: String::new(),
            message_at: 0,
            changed: false,
            busy: None,
            version: 0,
            undo: vec![],
            redo: vec![],
            last_tag: String::new(),
            last_at: 0,
            rec_last: None,
            late: BTreeSet::new(),
            song_start: 0,
            watch_master: false,
            previewing: false,
            down: HashMap::new(),
            blips: vec![],
            start: Instant::now(),
            now: 0,
            retry_at: 0,
            save_at: 0,
            seen_bus: 0,
            was_playing: false,
            jobs: channel(),
            paths,
        };
        s.begin();
        if sound {
            if let Err(e) = s.out.open(&s.core) {
                s.say(format!("Audio could not start: {e}"));
                s.out.stat.lost.store(true, Relaxed);
            }
        }
        s
    }
    /// Computes this many frames without an output, for tests and pictures.
    pub fn pump(&mut self, frames: usize) -> Vec<f32> {
        let mut b = vec![0f32; frames * 2];
        self.core.lock().unwrap_or_else(|e| e.into_inner()).render(&mut b);
        b
    }
    /// Milliseconds since the start, renewed once per frame.
    pub fn now(&self) -> u64 {
        self.now
    }
    pub fn t(&self) -> &Track {
        &self.p.tracks[self.track]
    }
    pub fn t_mut(&mut self) -> &mut Track {
        &mut self.p.tracks[self.track]
    }
    pub fn clip(&self) -> Option<&Clip> {
        self.t().clips[self.slot[self.track]].as_ref()
    }
    pub fn clip_mut(&mut self) -> Option<&mut Clip> {
        let s = self.slot[self.track];
        self.t_mut().clips[s].as_mut()
    }
    pub fn select(&mut self, b: usize) {
        self.bus = b.min(BUSES - 1);
        if b < TRACKS {
            self.track = b;
        }
        if !self.watch_master {
            self.e.sh.scope_of.store(self.bus as i32, Relaxed);
        }
    }
    pub fn metro(&self) -> bool {
        self.prefs.flag("metro", false)
    }
    pub fn velocity(&self) -> i32 {
        self.prefs.int("velocity", 100)
    }
    pub fn set_velocity(&mut self, v: i32) {
        self.prefs.set("velocity", v.clamp(1, 127));
    }
    pub fn count_in(&self) -> bool {
        self.prefs.flag("countIn", true)
    }
    /// Recorded notes snap to this many ticks; 0 keeps them as played.
    pub fn rec_snap(&self) -> i32 {
        self.prefs.int("recSnap", STEP)
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.message = s.into();
        self.message_at = self.now;
    }
    pub fn hush(&mut self) {
        self.message.clear();
    }
    pub fn showing(&self) -> bool {
        !self.message.is_empty() && self.now - self.message_at < 2600
    }

    // ---- start and stop ----
    fn auto_file(&self) -> PathBuf {
        self.paths.home.join("autosave.json")
    }
    fn begin(&mut self) {
        let f = self.auto_file();
        let old = std::fs::read_to_string(&f).ok().and_then(|t| {
            let p = Project::parse(&t);
            if p.is_err() {
                let _ = std::fs::rename(&f, self.paths.home.join("autosave-damaged.json"));
            }
            p.ok()
        });
        match old {
            Some(p) => self.open(p),
            None => self.fresh(true),
        }
    }
    fn first_scene(&mut self) {
        for i in 0..TRACKS {
            if self.p.tracks[i].clips[0].is_some() {
                self.launch(i, Some(0));
            }
        }
    }
    /// Keeps the open project for the next start.
    pub fn close(&mut self) {
        self.stop();
        self.autosave();
        self.out.close();
    }
    /// Keeps the open project as it is now, in case the app is ended or the device falls asleep.
    pub fn autosave(&mut self) {
        self.save_at = self.now;
        let f = self.auto_file();
        self.save(&f);
    }
    fn save(&mut self, f: &Path) -> bool {
        match files::write_safe(f, self.p.json().as_bytes()) {
            Ok(()) => true,
            Err(e) => {
                self.say(format!("Could not save: {e}"));
                false
            }
        }
    }

    // ---- projects ----
    pub fn open(&mut self, q: Project) {
        self.e.send(Cmd::Stop);
        self.e.send(Cmd::Panic);
        self.p = q;
        self.undo.clear();
        self.redo.clear();
        self.last_tag.clear();
        self.down.clear();
        self.previewing = false;
        for i in 0..TRACKS {
            self.e.send(Cmd::Launch(i, None));
            self.slot[i] = self.p.tracks[i].clips.iter().position(Option::is_some).unwrap_or(0);
        }
        load_all(&mut self.e, &self.p, &self.samples, true);
        self.select(0);
        self.rec = false;
        self.song_start = 0;
        self.flags();
        self.changed = false;
        self.version += 1;
    }
    fn flags(&mut self) {
        let sh = &self.e.sh;
        sh.bpm.set(self.p.bpm);
        sh.swing.set(self.p.swing);
        sh.song_mode.store(self.p.song_mode, Relaxed);
        sh.metro.store(self.metro(), Relaxed);
        sh.rec.store(self.rec, Relaxed);
        sh.quant.store(self.p.quant, Relaxed);
    }
    /// Newest first.
    pub fn projects(&self) -> Vec<String> {
        let mut l: Vec<_> = std::fs::read_dir(self.paths.home.join("projects"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().to_str()?.strip_suffix(".json")?.to_string())))
            .filter(|(_, n)| !n.starts_with('.'))
            .collect();
        l.sort_by(|a, b| b.cmp(a));
        l.into_iter().map(|(_, n)| n).collect()
    }
    fn file(&self, n: &str) -> PathBuf {
        self.paths.home.join("projects").join(files::clean(n, 40, "Untitled") + ".json")
    }
    pub fn exists(&self, n: &str) -> bool {
        self.file(n).exists()
    }
    pub fn save_as(&mut self, n: &str) {
        let f = self.file(n);
        self.p.name = files::clean(n, 40, "Untitled");
        if self.save(&f) {
            self.changed = false;
            self.say(format!("Saved {}", self.p.name));
        }
        self.version += 1;
    }
    pub fn load(&mut self, n: &str) {
        match std::fs::read_to_string(self.file(n)).map_err(|e| e.to_string()).and_then(|t| Project::parse(&t)) {
            Ok(q) => {
                self.open(q);
                self.say(format!("Opened {n}"));
            }
            Err(e) => self.say(format!("{n} could not be opened: {e}")),
        }
    }
    pub fn delete(&mut self, n: &str) {
        match std::fs::remove_file(self.file(n)) {
            Ok(()) => self.say(format!("Deleted {n}")),
            Err(e) => self.say(format!("Could not delete {n}: {e}")),
        }
        self.version += 1;
    }
    pub fn fresh(&mut self, demo: bool) {
        self.open(if demo { presets::demo() } else { presets::blank() });
        if demo {
            self.first_scene();
        }
    }
    /// Writes the project and its samples to one file that the Android app can open too.
    pub fn save_bundle(&mut self, f: &Path) {
        match files::write_bundle(f, &self.p, &self.samples) {
            Ok(()) => self.say(format!("Saved {}", f.display())),
            Err(e) => self.say(format!("Could not save the file: {e}")),
        }
    }
    pub fn open_bundle(&mut self, f: &Path) {
        match files::read_bundle(f, &self.samples) {
            Ok(q) => {
                let n = q.name.clone();
                self.open(q);
                self.changed = true; // it is not among the saved projects yet
                self.say(format!("Opened {n}. Save keeps it on this computer"));
            }
            Err(e) => self.say(format!("This file could not be opened: {e}")),
        }
    }

    // ---- undo ----
    /// Remembers the project before a change. Changes with the same tag in quick succession, like turning one knob, count as one.
    pub fn mark(&mut self, tag: &str) {
        let same = !tag.is_empty() && tag == self.last_tag && self.now - self.last_at < 900;
        self.last_tag = tag.into();
        self.last_at = self.now;
        self.changed = true;
        if same {
            return;
        }
        self.undo.push(self.p.json());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self) {
        match self.undo.pop() {
            Some(s) => {
                self.redo.push(self.p.json());
                self.swap(&s, "Undo");
            }
            None => self.say("Nothing to undo"),
        }
    }
    pub fn redo(&mut self) {
        match self.redo.pop() {
            Some(s) => {
                self.undo.push(self.p.json());
                self.swap(&s, "Redo");
            }
            None => self.say("Nothing to redo"),
        }
    }
    fn swap(&mut self, s: &str, what: &str) {
        let Ok(q) = Project::parse(s) else { return };
        let old = std::mem::replace(&mut self.p, q);
        self.last_tag.clear();
        self.changed = true;
        for i in 0..BUSES {
            self.e.set_all(i, self.p.v(i));
        }
        for i in 0..TRACKS {
            for k in 0..SCENES {
                self.push_clip(i, k);
            }
            for k in 0..PADS {
                if old.tracks[i].samples[k] != self.p.tracks[i].samples[k] {
                    self.push_sample(i, k);
                }
            }
            self.e.send(Cmd::Free(i));
        }
        self.song();
        self.flags();
        self.say(what);
        self.version += 1;
    }
    fn push_sample(&mut self, t: usize, pad: usize) {
        let x = self.p.tracks[t].samples[pad].as_ref().and_then(|n| self.samples.get(n));
        self.e.send(Cmd::Sample(t, pad, x));
    }

    // ---- values ----
    pub fn spec(&self, b: usize, id: usize) -> Spec {
        params::spec(b, id, self.p.v(b))
    }
    pub fn get(&self, b: usize, id: usize) -> f32 {
        self.p.v(b)[id]
    }
    pub fn on(&self, b: usize, id: usize) -> bool {
        self.get(b, id) > 0.5
    }
    /// What is heard right now: automation moves knobs on the screen too.
    pub fn shown(&self, b: usize, id: usize) -> f32 {
        if b == self.seen_bus && b < TRACKS && self.live.auto[id] { self.live.values[id] } else { self.get(b, id) }
    }
    pub fn automated(&self, b: usize, id: usize) -> bool {
        let Some(t) = self.p.tracks.get(b) else { return false };
        let s = usize::try_from(self.live.slot[b]).unwrap_or(self.slot[b]);
        t.clips[s].as_ref().is_some_and(|c| c.lanes.contains_key(&id))
    }
    pub fn set(&mut self, b: usize, id: usize, v: f32) {
        let s = self.spec(b, id);
        let x = s.fit(v);
        if x == self.p.v(b)[id] || !x.is_finite() {
            return;
        }
        self.mark(&format!("v{b}.{id}"));
        let a = self.p.v_mut(b);
        if (p::FX..p::FX + 40).contains(&id) && (id - p::FX) % 10 == 0 {
            params::load(a, (id - p::FX) / 10, x as usize);
            self.e.set_all(b, a);
            self.version += 1;
            return;
        }
        a[id] = x;
        if id == p::T_TYPE || s.names.is_some() {
            self.version += 1;
        }
        let recording = self.rec && self.live.playing && b < TRACKS;
        self.e.set(b, id, x, !recording);
        if recording {
            self.record(b, id, x);
        }
    }
    pub fn flip(&mut self, b: usize, id: usize) {
        self.set(b, id, 1.0 - self.get(b, id));
    }
    /// Removes automation if there is any, otherwise goes back to the start value.
    pub fn reset(&mut self, b: usize, id: usize) {
        if self.automated(b, id) {
            self.mark("");
            for i in 0..SCENES {
                if self.p.tracks[b].clips[i].as_mut().is_some_and(|c| c.lanes.remove(&id).is_some()) {
                    self.push_clip(b, i);
                }
            }
            self.say("Automation removed");
        } else {
            self.set(b, id, self.spec(b, id).def);
        }
    }
    pub fn push_values(&mut self, b: usize) {
        self.e.set_all(b, self.p.v(b));
        self.version += 1;
    }

    // ---- automation recording ----
    /// The clip that sounds on a track and the place in it.
    pub fn heard(&self, b: usize) -> Option<(usize, i32)> {
        if !self.live.playing {
            return None;
        }
        let t = &self.p.tracks[b];
        let s = if self.p.song_mode {
            let bar = (self.live.pos / BAR as f32) as i32;
            t.blocks.iter().rfind(|k| bar >= k.bar && bar < k.end())?.clip
        } else {
            usize::try_from(self.live.slot[b]).ok()?
        };
        t.clips[s].as_ref().map(|_| (s, self.live.clip_pos[b] as i32))
    }
    fn record(&mut self, b: usize, id: usize, x: f32) {
        let Some((s, pos)) = self.heard(b) else { return };
        let Some(c) = &mut self.p.tracks[b].clips[s] else { return };
        let l = c.lane(id);
        let st = ((pos / STEP).max(0) as usize).min(l.len() - 1);
        if let Some((_, _, mut k)) = self.rec_last.filter(|r| (r.0, r.1) == (b, id)) {
            for _ in 0..8 {
                if k == st {
                    break;
                }
                k = (k + 1) % l.len();
                l[k] = x;
            }
        }
        l[st] = x;
        self.rec_last = Some((b, id, st));
        self.late.insert((b, s));
    }

    // ---- transport ----
    pub fn play(&mut self, from: i32) {
        let count = self.rec && self.count_in() && from == 0;
        self.e.send(Cmd::Play(if count { -BAR } else { from * BAR }));
    }
    pub fn stop(&mut self) {
        self.e.send(Cmd::Stop);
        if self.rec {
            self.rec = false;
            self.flags();
        }
    }
    pub fn toggle(&mut self) {
        if self.live.playing { self.stop() } else { self.play(if self.p.song_mode { self.song_start } else { 0 }) }
    }
    pub fn seek(&mut self, bar: i32) {
        self.song_start = bar.max(0);
        if self.live.playing && self.p.song_mode {
            self.e.send(Cmd::Seek(self.song_start * BAR));
        }
    }
    /// Turns recording on; from standstill it also starts playing the selected clip, which is made if the place is empty.
    pub fn toggle_rec(&mut self) {
        self.rec = !self.rec;
        self.rec_last = None;
        if self.rec {
            self.mark("");
            for i in 0..TRACKS {
                self.e.send(Cmd::Free(i));
            }
            if !self.p.song_mode {
                let (t, s) = (self.track, self.slot[self.track]);
                if self.clip().is_none() {
                    self.p.tracks[t].clips[s] = Some(self.new_clip());
                    self.push_clip(t, s);
                    self.version += 1;
                }
                if self.live.slot[t] != s as i32 {
                    self.launch(t, Some(s));
                }
            }
            self.flags();
            if !self.live.playing {
                self.play(if self.p.song_mode { self.song_start } else { 0 });
            }
        } else {
            self.flags();
        }
    }
    pub fn launch(&mut self, t: usize, s: Option<usize>) {
        self.e.send(Cmd::Launch(t, s));
    }
    pub fn scene(&mut self, s: usize) {
        for i in 0..TRACKS {
            if self.p.tracks[i].clips[s].is_some() {
                self.launch(i, Some(s));
                self.slot[i] = s;
            } else {
                self.launch(i, None);
            }
        }
        if !self.live.playing {
            if self.p.song_mode {
                self.set_song(false);
            }
            self.play(0);
        }
    }
    pub fn stop_all(&mut self) {
        (0..TRACKS).for_each(|i| self.launch(i, None));
    }
    pub fn set_song(&mut self, on: bool) {
        self.p.song_mode = on;
        self.flags();
        if self.live.playing {
            self.stop();
            self.play(if on { self.song_start } else { 0 });
        }
        self.version += 1;
    }
    pub fn set_bpm(&mut self, v: f32) {
        self.mark("bpm");
        self.p.bpm = (round(v * 10.0) as f32 / 10.0).clamp(40.0, 240.0);
        self.flags();
    }
    pub fn set_swing(&mut self, v: f32) {
        self.mark("swing");
        self.p.swing = v.clamp(0.0, 1.0);
        self.flags();
    }
    pub fn set_metro(&mut self, on: bool) {
        self.prefs.set("metro", on);
        self.flags();
    }
    pub fn set_quant(&mut self, q: i32) {
        self.p.quant = q;
        self.flags();
    }
    /// The picture on the TAPE page shows the master, whatever is selected.
    pub fn watch_master(&mut self, on: bool) {
        self.watch_master = on;
        self.e.sh.scope_of.store(if on { MASTER } else { self.bus } as i32, Relaxed);
    }
    pub fn tape_stop(&mut self, on: bool) {
        self.e.sh.tape_stop.store(on, Relaxed);
    }

    // ---- clips and song ----
    pub fn push_clip(&mut self, t: usize, s: usize) {
        send_clip(&mut self.e, t, s, self.p.tracks[t].clips[s].as_ref());
    }
    /// Sends the selected clip again after it was changed directly.
    pub fn push(&mut self) {
        self.push_clip(self.track, self.slot[self.track]);
    }
    pub fn new_clip(&self) -> Clip {
        Clip::new(BAR * if self.t().drum() { 1 } else { 2 }, vec![])
    }
    /// Changes the selected clip (making it first when needed) as one undo step.
    pub fn edit(&mut self, tag: &str, f: impl FnOnce(&mut Clip)) {
        self.mark(tag);
        if self.clip().is_none() {
            let (c, s) = (self.new_clip(), self.slot[self.track]);
            self.t_mut().clips[s] = Some(c);
            self.version += 1;
        }
        if let Some(c) = self.clip_mut() {
            f(c);
        }
        self.push();
    }
    /// The same, but does nothing when there is no clip.
    pub fn edit_old(&mut self, tag: &str, f: impl FnOnce(&mut Clip)) {
        if self.clip().is_some() {
            self.edit(tag, f);
        }
    }
    pub fn put_clip(&mut self, t: usize, s: usize, c: Option<Clip>) {
        self.mark("");
        self.p.tracks[t].clips[s] = c;
        self.push_clip(t, s);
        self.song();
        self.version += 1;
    }
    fn song(&mut self) {
        send_song(&mut self.e, &self.p, true);
    }
    pub fn edit_song(&mut self, tag: &str, f: impl FnOnce(&mut Project)) {
        self.mark(tag);
        f(&mut self.p);
        for t in &mut self.p.tracks {
            t.blocks.sort_by_key(|b| b.bar);
        }
        self.song();
    }
    /// Lets the selected clip sound like `c` without changing the project; None brings the real one back.
    pub fn preview(&mut self, c: Option<&Clip>) {
        let (t, s) = (self.track, self.slot[self.track]);
        self.previewing = c.is_some();
        if c.is_none() {
            return self.push_clip(t, s);
        }
        send_clip(&mut self.e, t, s, c);
        if self.p.song_mode {
            self.p.song_mode = false;
            self.flags();
        }
        self.launch(t, Some(s));
        if !self.live.playing {
            self.e.send(Cmd::Play(0));
        }
    }

    // ---- playing ----
    /// The notes that one of 16 pads plays on the selected synth track.
    pub fn pad_notes(&self, i: usize) -> Vec<i32> {
        let (t, p) = (self.t(), &self.p);
        if t.chords {
            let c = Chord::new(i as i32 % 8, (i >= 8) as usize);
            return theory::voices(&[c], p.root, p.sc(), (t.octave - 1).max(1), false)[0].iter().map(|n| (*n).clamp(0, 127)).collect();
        }
        let n = if p.lock { theory::degree(i as i32, t.octave, p.root, p.sc()) } else { (t.octave + 1) * 12 + p.root + i as i32 };
        vec![n.clamp(0, 127)]
    }
    fn notes_of(&self, i: usize) -> Vec<i32> {
        if self.t().drum() { vec![i as i32] } else { self.pad_notes(i) }
    }
    /// `key` identifies the finger or button, so that the same notes are let go again even if settings changed meanwhile.
    pub fn pad_down(&mut self, key: u64, i: usize, vel: Option<f32>) {
        self.pad_up(key);
        if self.t().drum() {
            self.pad = i.min(PADS - 1);
        }
        let n = self.notes_of(i);
        let vel = vel.unwrap_or(self.velocity() as f32 / 127.0);
        for x in &n {
            self.e.send(Cmd::NoteOn(self.track, *x, vel));
        }
        self.down.insert(key, (self.track, n));
    }
    pub fn pad_up(&mut self, key: u64) {
        if let Some((t, n)) = self.down.remove(&key) {
            n.iter().for_each(|x| self.e.send(Cmd::NoteOff(t, *x)));
        }
    }
    pub fn all_up(&mut self) {
        let k: Vec<u64> = self.down.keys().copied().collect();
        k.into_iter().for_each(|k| self.pad_up(k));
    }
    pub fn is_down(&self, i: usize) -> bool {
        !self.down.is_empty() && {
            let n = self.notes_of(i);
            self.down.values().any(|(t, m)| *t == self.track && *m == n)
        }
    }
    /// Plays notes for a moment, to hear what was just put down.
    pub fn blip(&mut self, n: &[i32], vel: f32, ms: u64) {
        for x in n {
            self.e.send(Cmd::NoteOn(self.track, *x, vel));
        }
        self.blips.push((self.now + ms, self.track, n.to_vec()));
    }
    pub fn panic(&mut self) {
        self.down.clear();
        self.e.send(Cmd::Panic);
        self.say("All sound off");
    }

    // ---- once per frame ----
    /// Something is going on that the screen should show.
    pub fn lively(&self) -> bool {
        self.live.playing || self.live.voices > 0 || self.live.peak[MASTER][0] > 0.002 || self.showing() || self.busy.is_some() || !self.blips.is_empty()
    }
    pub fn frame(&mut self) {
        self.now = self.start.elapsed().as_millis() as u64;
        while let Ok(j) = self.jobs.1.try_recv() {
            j(self);
        }
        self.e.flush();
        let sh = self.e.sh.clone();
        sh.look_at.store(self.bus as i32, Relaxed);
        let l = &mut self.live;
        l.pos = self.e.pos() as f32;
        l.playing = sh.playing.load(Relaxed);
        l.load = self.out.stat.load();
        l.dropouts = self.out.stat.dropouts.load(Relaxed);
        l.reduction = sh.reduction.get();
        l.voices = sh.voices.load(Relaxed);
        for i in 0..TRACKS {
            l.slot[i] = sh.slot[i].load(Relaxed);
            l.queued[i] = sh.queued[i].load(Relaxed);
            l.clip_pos[i] = sh.clip_pos[i].get();
        }
        for b in 0..BUSES {
            l.peak[b] = [sh.peak[b][0].get(), sh.peak[b][1].get()];
        }
        l.flash = std::array::from_fn(|i| sh.flash[self.track][i].get());
        l.fx = std::array::from_fn(|i| sh.fx_meter[self.bus][i].get());
        l.values = std::array::from_fn(|i| sh.values[i].get());
        l.auto = std::array::from_fn(|i| sh.auto[i].load(Relaxed));
        if self.watch_master {
            let w = sh.scope_w.load(Relaxed) as usize + 1024;
            l.scope = std::array::from_fn(|i| sh.scope[(w + i) & 2047].get());
        }
        self.seen_bus = self.bus;

        let now = self.now;
        let (over, still) = std::mem::take(&mut self.blips).into_iter().partition(|b| b.0 <= now);
        self.blips = still;
        for (_, t, n) in over as Vec<(u64, usize, Vec<i32>)> {
            n.iter().for_each(|x| self.e.send(Cmd::NoteOff(t, *x)));
        }
        while let Some(x) = self.e.taken() {
            self.take(x);
        }
        for (t, s) in std::mem::take(&mut self.late) {
            self.push_clip(t, s);
        }
        if self.rec && !self.live.playing && self.was_playing {
            self.rec = false;
            self.flags();
        }
        self.was_playing = self.live.playing;
        if self.sound && self.out.stat.lost.load(Relaxed) && now > self.retry_at {
            self.retry_at = now + 1000;
            if self.out.open(&self.core).is_ok() {
                self.say("Audio output changed");
            }
        }
        if self.changed && now - self.save_at > 30000 {
            self.save_at = now;
            self.autosave();
            self.e.tidy();
        }
    }
    /// Puts a note that was played while recording into its clip.
    fn take(&mut self, x: engine::Taken) {
        let (q, drum) = (self.rec_snap(), self.p.tracks[x.track].drum());
        let Some(c) = &mut self.p.tracks[x.track].clips[x.slot] else { return };
        let st = if q > 0 { (x.start + q / 2) / q * q } else { x.start } % c.len;
        let len = if q > 0 && !drum { x.len.max(q / 2) } else { x.len.max(6) };
        c.notes.retain(|n| n.start != st || n.pitch != x.pitch);
        c.notes.push(Note::new(st, len.min(c.len), x.pitch, round(x.vel * 127.0).clamp(1, 127)));
        self.late.insert((x.track, x.slot));
        self.changed = true;
    }

    // ---- sounds and files ----
    /// A sound or kit by name, on the selected track.
    pub fn preset(&mut self, name: &str) {
        self.mark("");
        presets::apply(self.t_mut(), name);
        self.push_values(self.track);
    }
    pub fn set_sample(&mut self, pad: usize, name: Option<String>) {
        self.mark("");
        let b = p::drum(pad, 0);
        let some = name.is_some();
        let t = self.t_mut();
        t.samples[pad] = name;
        if some && t.v[b] as i32 != params::SAMPLE {
            t.v[b..b + 5].copy_from_slice(&[params::SAMPLE as f32, 0.0, 1.0, 0.0, 0.0]);
        }
        self.push_sample(self.track, pad);
        self.push_values(self.track);
    }
    pub fn import(&mut self, f: PathBuf, pad: usize) {
        let (t, s, tx) = (self.track, self.samples.clone(), self.jobs.0.clone());
        self.say("Reading the sample...");
        std::thread::spawn(move || {
            let r = s.import(&f).inspect(|n| _ = s.get(n));
            let _ = tx.send(Box::new(move |s: &mut Studio| match r {
                Ok(n) => {
                    if s.track == t {
                        s.set_sample(pad, Some(n.clone()));
                        s.blip(&[pad as i32], 0.7, 220);
                    }
                    s.say(format!("Loaded {}", n.trim_end_matches(".wav")));
                }
                Err(e) => s.say(format!("Could not read this file: {e}")),
            }));
        });
    }
    pub fn export(&mut self, stems: bool) {
        if self.busy.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let x = Export {
            p: self.p.clone(),
            samples: self.samples.clone(),
            dir: self.paths.music.clone(),
            slots: std::array::from_fn(|i| usize::try_from(self.live.slot[i]).unwrap_or(self.slot[i])),
            progress: progress.clone(),
        };
        self.busy = Some(progress);
        self.version += 1;
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let r = x.run(stems);
            let m = match r {
                _ if x.progress.cancelled.load(Relaxed) => "Export cancelled".into(),
                Ok(f) if f.len() == 1 => format!("Saved {}", x.dir.join(&f[0]).display()),
                Ok(f) => format!("Saved {} files to {}", f.len(), x.dir.display()),
                Err(e) => format!("Export failed: {e}"),
            };
            let _ = tx.send(Box::new(move |s: &mut Studio| {
                s.busy = None;
                s.say(m);
                s.version += 1;
            }));
        });
    }
}
