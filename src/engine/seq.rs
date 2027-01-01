//! Sequencer, mixer and everything in between.
use super::drum::{Drums, Sample};
use super::dsp::*;
use super::fx::{Clock, Fx, Mem, Tape, peak};
use super::osc::Wavetables;
use super::synth::Synth;
use rtrb::{Consumer, Producer, RingBuffer};
use std::any::Any;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};

pub struct Note {
    pub start: i32,
    pub len: i32,
    pub pitch: i32,
    pub vel: f32,
}
/// One value per step, NaN = leave alone.
pub struct Lane {
    pub param: usize,
    pub v: Vec<f32>,
}
pub struct Clip {
    pub len: i32,
    pub notes: Vec<Note>,
    pub lanes: Vec<Lane>,
}
/// A clip on the timeline, all in ticks.
pub struct Block {
    pub start: i32,
    pub len: i32,
    pub clip: usize,
}
#[derive(Default)]
pub struct Song {
    pub b: [Vec<Block>; TRACKS],
    pub end: i32,
    pub loop_a: i32,
    pub loop_b: i32,
    pub looped: bool,
}
/// A note played while recording.
#[derive(Clone, Copy, Debug)]
pub struct Taken {
    pub track: usize,
    pub slot: usize,
    pub start: i32,
    pub len: i32,
    pub pitch: i32,
    pub vel: f32,
}
pub enum Cmd {
    NoteOn(usize, i32, f32),
    NoteOff(usize, i32),
    /// Start at this tick; negative ticks count in.
    Play(i32),
    Stop,
    Seek(i32),
    /// Clip to play next on a track, or None to fall silent.
    Launch(usize, Option<usize>),
    /// Recorded knob movements take over again on this track.
    Free(usize),
    Panic,
    Clip(usize, usize, Option<Arc<Clip>>),
    Song(Arc<Song>),
    Sample(usize, usize, Option<Arc<Sample>>),
}

/// A float that two threads can use.
pub struct F(AtomicU32);
impl F {
    fn new(v: f32) -> F {
        F(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
}
fn floats<const N: usize>() -> [F; N] {
    std::array::from_fn(|_| F::new(0.0))
}

pub struct Shared {
    par: [[F; NP]; BUSES],
    /// Moved by the player, which overrides automation.
    hand: [[AtomicU8; NP]; TRACKS],
    pub bpm: F,
    pub swing: F,
    pub song_mode: AtomicBool,
    pub metro: AtomicBool,
    pub rec: AtomicBool,
    pub tape_stop: AtomicBool,
    pub quant: AtomicI32,
    /// Only this track is heard, without the master's effects; -1 = everything.
    pub stem: AtomicI32,
    pub scope_of: AtomicI32,
    /// The bus whose smoothed values are written to `values`.
    pub look_at: AtomicI32,
    // read by the screen
    pos: AtomicU64,
    pub playing: AtomicBool,
    pub slot: [AtomicI32; TRACKS],
    /// -2 = nothing waiting.
    pub queued: [AtomicI32; TRACKS],
    pub clip_pos: [F; TRACKS],
    pub peak: [[F; 2]; BUSES],
    pub fx_meter: [[F; SLOTS]; BUSES],
    pub flash: [[F; PADS]; TRACKS],
    pub reduction: F,
    pub voices: AtomicI32,
    pub values: [F; NP],
    pub auto: [AtomicBool; NP],
    pub scope: [F; 2048],
    pub scope_w: AtomicU32,
}

/// The app's side of the engine.
pub struct Engine {
    pub sh: Arc<Shared>,
    tx: Producer<Cmd>,
    late: VecDeque<Cmd>,
    taken: Consumer<Taken>,
    /// Everything handed to the audio thread is also kept here, so that it is always freed on this side.
    keep: Vec<Arc<dyn Any + Send + Sync>>,
}

impl Engine {
    /// The core is boxed because it is large.
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> (Engine, Box<Core>) {
        Wavetables::get();
        let sh = Arc::new(Shared {
            par: std::array::from_fn(|_| floats()),
            hand: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(0))),
            bpm: F::new(120.0),
            swing: F::new(0.0),
            song_mode: false.into(),
            metro: false.into(),
            rec: false.into(),
            tape_stop: false.into(),
            quant: BAR.into(),
            stem: (-1).into(),
            scope_of: (MASTER as i32).into(),
            look_at: 0.into(),
            pos: 0.into(),
            playing: false.into(),
            slot: std::array::from_fn(|_| AtomicI32::new(-1)),
            queued: std::array::from_fn(|_| AtomicI32::new(-2)),
            clip_pos: floats(),
            peak: std::array::from_fn(|_| floats()),
            fx_meter: std::array::from_fn(|_| floats()),
            flash: std::array::from_fn(|_| floats()),
            reduction: F::new(0.0),
            voices: 0.into(),
            values: floats(),
            auto: std::array::from_fn(|_| AtomicBool::new(false)),
            scope: floats(),
            scope_w: 0.into(),
        });
        let (tx, rx) = RingBuffer::new(4096);
        let (taken_tx, taken) = RingBuffer::new(256);
        (Engine { sh: sh.clone(), tx, late: VecDeque::new(), taken, keep: Vec::new() }, Core::new(sh, rx, taken_tx))
    }
    pub fn set(&self, b: usize, id: usize, v: f32, by_hand: bool) {
        if b >= BUSES || id >= NP || !v.is_finite() {
            return;
        }
        self.sh.par[b][id].set(v);
        if by_hand && b < TRACKS {
            self.sh.hand[b][id].store(1, Relaxed);
        }
    }
    pub fn set_all(&self, b: usize, v: &[f32; NP]) {
        for (i, v) in v.iter().enumerate() {
            self.set(b, i, *v, false);
        }
    }
    /// Queues a command. If the audio thread is not taking any, they wait here in order.
    pub fn send(&mut self, c: Cmd) {
        match &c {
            Cmd::Clip(_, _, Some(x)) => self.keep.push(x.clone()),
            Cmd::Song(x) => self.keep.push(x.clone()),
            Cmd::Sample(_, _, Some(x)) => self.keep.push(x.clone()),
            _ => {}
        }
        self.late.push_back(c);
        self.flush();
    }
    pub fn flush(&mut self) {
        while let Some(c) = self.late.pop_front() {
            if let Err(rtrb::PushError::Full(c)) = self.tx.push(c) {
                self.late.push_front(c);
                break;
            }
        }
        if self.keep.len() > 400 {
            self.tidy();
        }
    }
    /// Frees what the audio thread no longer uses.
    pub fn tidy(&mut self) {
        self.keep.retain(|x| Arc::strong_count(x) > 1);
    }
    pub fn taken(&mut self) -> Option<Taken> {
        self.taken.pop().ok()
    }
    pub fn pos(&self) -> f64 {
        f64::from_bits(self.sh.pos.load(Relaxed))
    }
}

/// Song position counts 1/65536 tick, in whole numbers, so that no note is ever missed or doubled at a boundary.
const U: i64 = 65536;

#[derive(Clone, Copy, Default)]
struct Sounding {
    pitch: i32,
    off: i64,
}
#[derive(Clone, Copy, Default)]
struct Live {
    pitch: i32,
    slot: usize,
    start: i32,
    at: i64,
    vel: f32,
}
#[derive(Default)]
struct Track {
    synth: Synth,
    drums: Drums,
    fx: [Fx; SLOTS],
    slot: i32,
    queued: i32,
    launched: i64,
    on: Few<Sounding, 48>,
    live: Few<Live, 16>,
    cur_slot: i32,
    cur_pos: i64,
    quiet: usize,
    // arpeggiator
    held: Few<(i32, f32), 16>,
    arp_step: i32,
    arp_notes: Few<i32, 8>,
    arp_off: i64,
}
#[derive(Default)]
struct Bus {
    fx: [Fx; SLOTS],
    gl: f32,
    gr: f32,
    quiet: usize,
}

/// A short list that never allocates; what does not fit is dropped.
#[derive(Clone, Copy)]
struct Few<T, const N: usize> {
    d: [T; N],
    n: usize,
}
impl<T: Copy + Default, const N: usize> Default for Few<T, N> {
    fn default() -> Self {
        Few { d: [T::default(); N], n: 0 }
    }
}
impl<T: Copy + Default, const N: usize> Few<T, N> {
    fn push(&mut self, x: T) {
        if self.n < N {
            self.d[self.n] = x;
            self.n += 1;
        }
    }
    fn all(&self) -> &[T] {
        &self.d[..self.n]
    }
    /// Removes an entry and puts the last one in its place.
    fn swap_remove(&mut self, i: usize) {
        self.n -= 1;
        self.d[i] = self.d[self.n];
    }
}

pub struct Core {
    sh: Arc<Shared>,
    rx: Consumer<Cmd>,
    taken: Producer<Taken>,
    tgt: [[f32; NP]; BUSES],
    eff: [[f32; NP]; BUSES],
    auto_on: [[bool; NP]; TRACKS],
    tr: [Track; TRACKS],
    bus: [Bus; BUSES],
    clips: [[Option<Arc<Clip>>; SCENES]; TRACKS],
    song: Arc<Song>,
    pos: i64,
    free: i64,
    rem: f64,
    playing: bool,
    rng: Rng,
    tape: Tape,
    tape_mem: Mem,
    stop_mem: Mem,
    stop_at: f64,
    stop_rate: f32,
    stop_mix: f32,
    lim_env: f32,
    lim_want: f32,
    lim_hold: i32,
    lim_mem: Mem,
    click_ph: f32,
    click_env: f32,
    click_hz: f32,
    fifo: [f32; BL * 2],
    have: usize,
}

/// Parameters that jump instead of gliding between automation steps.
fn stepped(id: usize) -> bool {
    use p::*;
    match id {
        _ if id >= DRUM => matches!((id - DRUM) % D_SIZE, D_MODEL | D_CHOKE),
        _ if (FX..FX + SLOTS * 10).contains(&id) => (id - FX) % 10 < 2,
        0 | 1 | 4 | 5 | 8 | 9 | 12 | 13 | F_TYPE | L1 | 36 | 38 | L2 | 41 | 43 | MODE | ARP_ON | ARP_MODE | ARP_RATE | ARP_OCT | T_TYPE | MUTE | SOLO => true,
        _ => false,
    }
}

impl Core {
    fn new(sh: Arc<Shared>, rx: Consumer<Cmd>, taken: Producer<Taken>) -> Box<Core> {
        Box::new(Core {
            sh,
            rx,
            taken,
            tgt: [[0.0; NP]; BUSES],
            eff: [[0.0; NP]; BUSES],
            auto_on: [[false; NP]; TRACKS],
            tr: std::array::from_fn(|_| Track { slot: -1, queued: -2, cur_slot: -1, ..Default::default() }),
            bus: Default::default(),
            clips: Default::default(),
            song: Arc::default(),
            pos: 0,
            free: 0,
            rem: 0.0,
            playing: false,
            rng: Rng::default(),
            tape: Tape::default(),
            tape_mem: Mem::default(),
            stop_mem: Mem::default(),
            stop_at: 0.0,
            stop_rate: 1.0,
            stop_mix: 0.0,
            lim_env: 1.0,
            lim_want: 1.0,
            lim_hold: 0,
            lim_mem: Mem::default(),
            click_ph: 0.0,
            click_env: 0.0,
            click_hz: 0.0,
            fifo: [0.0; BL * 2],
            have: 0,
        })
    }
    /// Fills interleaved stereo at 48 kHz.
    pub fn render(&mut self, mut out: &mut [f32]) {
        flush();
        while !out.is_empty() {
            if self.have == 0 {
                self.block();
                self.have = BL;
            }
            let k = (out.len() / 2).min(self.have);
            if k == 0 {
                return;
            }
            let from = (BL - self.have) * 2;
            let (now, rest) = out.split_at_mut(k * 2);
            now.copy_from_slice(&self.fifo[from..from + k * 2]);
            self.have -= k;
            out = rest;
        }
    }

    fn set_slot(&mut self, i: usize, s: i32) {
        self.tr[i].slot = s;
        self.sh.slot[i].store(s, Relaxed);
    }
    fn set_queue(&mut self, i: usize, s: i32) {
        self.tr[i].queued = s;
        self.sh.queued[i].store(s, Relaxed);
    }
    fn note_on(&mut self, i: usize, pitch: i32, vel: f32) {
        let t = &mut self.tr[i];
        let q = &self.tgt[i];
        if q[p::T_TYPE] > 0.5 {
            t.drums.hit(pitch as usize, vel, q);
        } else if q[p::ARP_ON] > 0.5 {
            let n = t.held.n;
            if let Some(h) = t.held.d[..n].iter_mut().find(|h| h.0 == pitch) {
                h.1 = vel;
            } else {
                if n == 0 {
                    t.arp_step = 0;
                }
                t.held.push((pitch, vel));
            }
        } else {
            t.synth.note_on(pitch, vel, q);
        }
    }
    fn note_off(&mut self, i: usize, pitch: i32) {
        let t = &mut self.tr[i];
        if let Some(k) = t.held.all().iter().position(|h| h.0 == pitch) {
            t.held.d.copy_within(k + 1.., k);
            t.held.n -= 1;
        }
        if self.tgt[i][p::T_TYPE] < 0.5 && !t.arp_notes.all().contains(&pitch) {
            t.synth.note_off(pitch, &self.tgt[i]);
        }
    }
    /// Ends the notes that the sequencer started on a track.
    fn seq_off(&mut self, i: usize) {
        for k in 0..self.tr[i].on.n {
            self.note_off(i, self.tr[i].on.d[k].pitch);
        }
        self.tr[i].on.n = 0;
    }
    fn quiet_all(&mut self) {
        for i in 0..TRACKS {
            self.seq_off(i);
            self.tr[i].held.n = 0;
            self.arp_stop(i);
            self.tr[i].synth.all_off();
        }
    }
    fn free_hands(&self, i: usize) {
        for x in &self.sh.hand[i] {
            x.store(0, Relaxed);
        }
    }
    fn start_play(&mut self, from: i64) {
        self.quiet_all();
        self.pos = from;
        self.rem = 0.0;
        self.playing = true;
        for i in 0..TRACKS {
            self.free_hands(i);
            self.tr[i].launched = from.max(0);
            if self.tr[i].queued != -2 {
                self.set_slot(i, self.tr[i].queued);
                self.set_queue(i, -2);
            }
            self.tr[i].live.n = 0;
        }
    }
    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::NoteOn(i, pitch, vel) => {
                self.note_on(i, pitch, vel);
                let (pos, rec) = (self.pos, self.playing && self.sh.rec.load(Relaxed));
                let t = &mut self.tr[i];
                if rec && t.cur_slot >= 0 {
                    t.live.push(Live { pitch, slot: t.cur_slot as usize, start: (t.cur_pos / U) as i32, at: pos, vel });
                }
            }
            Cmd::NoteOff(i, pitch) => {
                self.note_off(i, pitch);
                if let Some(k) = self.tr[i].live.all().iter().position(|l| l.pitch == pitch) {
                    self.take(i, self.tr[i].live.d[k]);
                    self.tr[i].live.swap_remove(k);
                }
            }
            Cmd::Play(at) => self.start_play(at as i64 * U),
            Cmd::Stop => {
                for k in 0..TRACKS {
                    for j in 0..self.tr[k].live.n {
                        self.take(k, self.tr[k].live.d[j]);
                    }
                    self.tr[k].live.n = 0;
                    self.set_queue(k, -2);
                    self.tr[k].cur_slot = -1;
                }
                self.playing = false;
                self.quiet_all();
                self.pos = 0;
            }
            Cmd::Seek(at) => {
                if self.playing {
                    self.start_play(at as i64 * U)
                }
            }
            Cmd::Launch(i, s) => {
                let s = s.map_or(-1, |s| s as i32);
                if self.playing { self.set_queue(i, s) } else { self.set_slot(i, s) }
            }
            Cmd::Free(i) => self.free_hands(i),
            Cmd::Panic => {
                self.quiet_all();
                for t in &mut self.tr {
                    t.drums.all_off();
                    t.synth.all_off();
                }
            }
            Cmd::Clip(t, s, c) => self.clips[t][s] = c,
            Cmd::Song(s) => self.song = s,
            Cmd::Sample(t, pad, s) => self.tr[t].drums.smp[pad] = s,
        }
    }
    fn take(&mut self, track: usize, l: Live) {
        let _ = self.taken.push(Taken { track, slot: l.slot, start: l.start, len: ((self.pos - l.at) / U).max(1) as i32, pitch: l.pitch, vel: l.vel });
    }

    /// Plays the part [a, b) of a clip; both ends are measured from the clip's start. `base` is the song position of `a`.
    fn fire(&mut self, i: usize, slot: usize, a: i64, b: i64, base: i64) {
        let Some(c) = self.clips[i][slot].clone().filter(|c| c.len > 0) else { return };
        let len = c.len as i64 * U;
        let la = a.rem_euclid(len);
        let lb = la + (b - a);
        self.tr[i].cur_slot = slot as i32;
        self.tr[i].cur_pos = la;
        self.sh.clip_pos[i].set((la as f64 / U as f64) as f32);
        let sw = (self.sh.swing.get() * STEP as f32 * 0.66 * U as f32) as i64;
        for n in &c.notes {
            if n.start >= c.len {
                continue;
            }
            let mut s = n.start as i64 * U;
            if (n.start / STEP) & 1 == 1 {
                s += sw;
            }
            if s >= len {
                s -= len;
            }
            let hit = if s >= la && s < lb {
                s - la
            } else if s + len < lb {
                s + len - la
            } else {
                continue;
            };
            if let Some(k) = self.tr[i].on.all().iter().position(|o| o.pitch == n.pitch) {
                self.note_off(i, n.pitch);
                self.tr[i].on.swap_remove(k);
            }
            self.note_on(i, n.pitch, n.vel);
            self.tr[i].on.push(Sounding { pitch: n.pitch, off: base + hit + n.len.max(1) as i64 * U - U / 8 });
        }
        for l in &c.lanes {
            if l.v.is_empty() || l.param >= NP {
                continue;
            }
            let x = la as f64 / U as f64 / STEP as f64;
            let k = (x as usize).min(l.v.len() - 1);
            let mut v = l.v[k];
            if v.is_nan() {
                continue;
            }
            let k2 = (k + 1) % l.v.len();
            if !stepped(l.param) && !l.v[k2].is_nan() && k2 > 0 {
                v += (l.v[k2] - v) * (x - k as f64) as f32;
            }
            self.auto_on[i][l.param] = true;
            if self.sh.hand[i][l.param].load(Relaxed) == 0 {
                self.tgt[i][l.param] = v;
            }
        }
    }

    fn sequence(&mut self, p0: i64, p1: i64) {
        let song = self.sh.song_mode.load(Relaxed).then(|| self.song.clone());
        let q = self.sh.quant.load(Relaxed) as i64;
        for i in 0..TRACKS {
            self.auto_on[i] = [false; NP];
            self.tr[i].cur_slot = -1;
            let mut k = 0;
            while k < self.tr[i].on.n {
                let o = self.tr[i].on.d[k];
                if o.off < p1 {
                    self.note_off(i, o.pitch);
                    self.tr[i].on.swap_remove(k);
                } else {
                    k += 1;
                }
            }
            if let Some(song) = &song {
                if p1 > 0 {
                    for b in &song.b[i] {
                        let bs = b.start as i64 * U;
                        let (a, e) = (p0.max(bs), p1.min(bs + b.len as i64 * U));
                        if a < e {
                            self.fire(i, b.clip, a - bs, e - bs, a);
                        }
                    }
                }
                continue;
            }
            let mut cut = p1;
            if self.tr[i].queued != -2 {
                let edge = if q == 0 {
                    p0.max(0)
                } else if p0 <= 0 {
                    0
                } else {
                    let g = q * U;
                    (p0 + g - 1) / g * g
                };
                if edge < p1 {
                    cut = edge.max(p0);
                }
            }
            let (slot, launched) = (self.tr[i].slot, self.tr[i].launched);
            if slot >= 0 && p0 < cut && cut > launched {
                let a = p0.max(launched);
                self.fire(i, slot as usize, a - launched, cut - launched, a);
            }
            if cut < p1 {
                self.seq_off(i);
                let s = self.tr[i].queued;
                self.set_slot(i, s);
                self.set_queue(i, -2);
                self.tr[i].launched = cut;
                self.free_hands(i);
                if s >= 0 {
                    self.fire(i, s as usize, 0, p1 - cut, cut);
                }
            }
        }
    }

    fn arp_stop(&mut self, i: usize) {
        let t = &mut self.tr[i];
        for n in t.arp_notes.all() {
            t.synth.note_off(*n, &self.tgt[i]);
        }
        t.arp_notes.n = 0;
    }
    fn arp(&mut self, i: usize, p0: i64, p1: i64) {
        let q = &self.tgt[i];
        if q[p::T_TYPE] > 0.5 {
            return;
        }
        let (on, rate, mode, oct, gate) = (q[p::ARP_ON] > 0.5, q[p::ARP_RATE], iround(q[p::ARP_MODE]), iround(q[p::ARP_OCT]).clamp(1, 4), q[p::ARP_GATE]);
        if !on {
            if self.tr[i].arp_notes.n > 0 {
                self.arp_stop(i);
            }
            self.tr[i].held.n = 0;
            return;
        }
        if self.tr[i].arp_notes.n > 0 && p1 > self.tr[i].arp_off {
            self.arp_stop(i);
        }
        if self.tr[i].held.n == 0 {
            return;
        }
        let r = (div_beats(rate) * PPQ as f32 * U as f32 + 0.5) as i64;
        if (p0 - 1).div_euclid(r) == (p1 - 1).div_euclid(r) {
            return;
        }
        self.arp_stop(i);
        let t = &mut self.tr[i];
        let mut held = t.held;
        let nh = held.n as i32;
        if mode != 4 {
            held.d[..held.n].sort_unstable_by_key(|h| h.0);
        }
        let n = nh * oct;
        let s = t.arp_step;
        t.arp_step += 1;
        let mut play = |k: i32| {
            let h = held.d[(k % nh) as usize];
            let note = (h.0 + 12 * (k / nh)).min(127);
            t.synth.note_on(note, h.1, &self.tgt[i]);
            t.arp_notes.push(note);
        };
        match mode {
            0 | 4 => play(s % n),
            1 => play(n - 1 - s % n),
            2 => {
                let c = if n > 1 { 2 * n - 2 } else { 1 };
                let k = s % c;
                play(if k < n { k } else { c - k })
            }
            3 => play((self.rng.uni() * n as f32) as i32 % n),
            _ => (0..nh.min(8)).for_each(|k| play(k + nh * (s % oct))),
        }
        self.tr[i].arp_off = p0 + (r as f64 * (0.08 + 0.9 * gate as f64)) as i64;
    }

    fn levels(&self, b: usize, l: &Buf, r: &Buf) {
        for (c, x) in [l, r].into_iter().enumerate() {
            self.sh.peak[b][c].set(x.iter().fold(self.sh.peak[b][c].get() * 0.9955, |m, x| maxf(m, x.abs())));
        }
        if self.sh.scope_of.load(Relaxed) == b as i32 {
            let w = self.sh.scope_w.load(Relaxed);
            for i in 0..BL {
                self.sh.scope[(w as usize + i) & 2047].set((l[i] + r[i]) * 0.5);
            }
            self.sh.scope_w.store(w.wrapping_add(BL as u32), Relaxed);
        }
    }

    fn block(&mut self) {
        while let Ok(c) = self.rx.pop() {
            self.command(c);
        }
        for (t, s) in self.tgt.iter_mut().zip(&self.sh.par) {
            for (t, s) in t.iter_mut().zip(s) {
                *t = s.get();
            }
        }
        let tempo = clampf(self.sh.bpm.get(), 20.0, 300.0);
        let d = tempo as f64 / 60.0 * PPQ as f64 * BL as f64 / SR as f64 * U as f64 + self.rem;
        let dt = d as i64;
        self.rem = d - dt as f64;
        let (p0, p1) = (self.pos, self.pos + dt);
        self.free += dt;
        if self.playing {
            self.sequence(p0, p1);
            if self.sh.metro.load(Relaxed) || p0 < 0 {
                let beat = PPQ as i64 * U;
                let n = (p1 - 1).div_euclid(beat);
                if (p0 - 1).div_euclid(beat) != n {
                    self.click_hz = if n.rem_euclid(4) == 0 { 1760.0 } else { 1174.7 };
                    self.click_env = 1.0;
                    self.click_ph = 0.0;
                }
            }
            for i in 0..TRACKS {
                self.arp(i, p0, p1);
            }
            self.pos = p1;
            if self.sh.song_mode.load(Relaxed) {
                let (a, b, end) = (self.song.loop_a as i64 * U, self.song.loop_b as i64 * U, self.song.end as i64 * U);
                if self.song.looped && b > a && p1 >= b && p0 < b {
                    for i in 0..TRACKS {
                        self.seq_off(i);
                    }
                    self.pos = a + (p1 - b);
                } else if end > 0 && p1 >= end && !self.song.looped {
                    self.command(Cmd::Stop);
                }
            }
        } else {
            for i in 0..TRACKS {
                self.auto_on[i] = [false; NP];
                self.arp(i, self.free - dt, self.free);
            }
        }
        self.sh.pos.store((self.pos as f64 / U as f64).to_bits(), Relaxed);
        self.sh.playing.store(self.playing, Relaxed);
        for (e, t) in self.eff.iter_mut().zip(&self.tgt) {
            for (e, t) in e.iter_mut().zip(t) {
                *e += (t - *e) * 0.16;
            }
        }
        let ck = Clock { beat: (if self.playing { self.pos } else { self.free }) as f64 / U as f64 / PPQ as f64, bpm: tempo, play: self.playing };

        let mut mix = [[[0.0f32; BL]; 2]; 3];
        let solo = self.tgt[..TRACKS].iter().any(|t| t[p::SOLO] > 0.5);
        let only = self.sh.stem.load(Relaxed);
        let mut voices = 0;
        for i in 0..TRACKS {
            let (mut l, mut r) = ([0.0; BL], [0.0; BL]);
            let (t, e, g) = (&mut self.tr[i], &self.eff[i], &self.tgt[i]);
            if !t.synth.idle() {
                t.synth.render(e, g, ck.beat, &mut l, &mut r);
            }
            if !t.drums.idle() {
                t.drums.render(e, g, &mut l, &mut r);
            }
            voices += t.synth.sounding();
            for (f, s) in t.drums.flash.iter().zip(&self.sh.flash[i]) {
                s.set(*f);
            }
            chain(&mut t.fx, e, g, &ck, &mut l, &mut r, &mut t.quiet, &self.sh.fx_meter[i]);
            let on = if only >= 0 { i as i32 == only } else { g[p::MUTE] < 0.5 && (!solo || g[p::SOLO] > 0.5) };
            strip(&mut self.bus[i], e, on, &mut l, &mut r);
            self.levels(i, &l, &r);
            let e = &self.eff[i];
            let (sa, sb) = (e[p::SEND_A] * e[p::SEND_A], e[p::SEND_B] * e[p::SEND_B]);
            for k in 0..BL {
                mix[0][0][k] += l[k];
                mix[0][1][k] += r[k];
                mix[1][0][k] += l[k] * sa;
                mix[1][1][k] += r[k] * sa;
                mix[2][0][k] += l[k] * sb;
                mix[2][1][k] += r[k] * sb;
            }
        }
        self.sh.voices.store(voices, Relaxed);
        let [main, sends @ ..] = &mut mix;
        for (n, [l, r]) in sends.iter_mut().enumerate() {
            let b = RET_A + n;
            let u = &mut self.bus[b];
            chain(&mut u.fx, &self.eff[b], &self.tgt[b], &ck, l, r, &mut u.quiet, &self.sh.fx_meter[b]);
            strip(u, &self.eff[b], self.tgt[b][p::MUTE] < 0.5, l, r);
            self.levels(b, l, r);
            for k in 0..BL {
                main[0][k] += l[k];
                main[1][k] += r[k];
            }
        }
        let [l, r] = main;
        if only < 0 {
            self.master(&ck, l, r);
        }
        self.levels(MASTER, l, r);
        for k in 0..BL {
            let mut click = 0.0;
            if self.click_env > 1e-4 {
                self.click_ph += self.click_hz / SRF;
                click = fsin(self.click_ph) * self.click_env * 0.25;
                self.click_env *= 0.9985;
            }
            self.fifo[k * 2] = clampf(l[k] + click, -1.0, 1.0);
            self.fifo[k * 2 + 1] = clampf(r[k] + click, -1.0, 1.0);
        }
        let b = self.sh.look_at.load(Relaxed) as usize % BUSES;
        for id in 0..NP {
            self.sh.values[id].set(self.eff[b][id]);
            self.sh.auto[id].store(b < TRACKS && self.auto_on[b][id] && self.sh.hand[b][id].load(Relaxed) == 0, Relaxed);
        }
    }

    fn master(&mut self, ck: &Clock, l: &mut Buf, r: &mut Buf) {
        let (q, t) = (&self.eff[MASTER], &self.tgt[MASTER]);
        let u = &mut self.bus[MASTER];
        chain(&mut u.fx, q, t, ck, l, r, &mut u.quiet, &self.sh.fx_meter[MASTER]);
        if t[p::T_ON] > 0.5 {
            self.tape.run(&q[..8], iround(t[p::T_SPEED]), &mut self.tape_mem, l, r);
        }
        strip(u, q, true, l, r);
        // tape stop: playback slows down inside a recording of the last seconds, then returns to the live sound
        let stop = self.sh.tape_stop.load(Relaxed);
        let rate = 1.0 / (SRF * (0.15 + t[p::T_STOP] * t[p::T_STOP] * 2.2));
        for i in 0..BL {
            self.stop_mem.put(l[i], r[i]);
            if stop {
                self.stop_mix = minf(1.0, self.stop_mix + 0.004);
                self.stop_rate = maxf(0.0, self.stop_rate - rate);
                self.stop_at += (1.0 - self.stop_rate) as f64;
            } else {
                self.stop_mix = maxf(0.0, self.stop_mix - 0.0015);
                if self.stop_mix == 0.0 {
                    self.stop_rate = 1.0;
                    self.stop_at = 0.0;
                } else {
                    self.stop_at += (1.0 - self.stop_rate) as f64;
                }
            }
            self.stop_at = self.stop_at.min((Mem::N - 8) as f64);
            if self.stop_mix > 0.0 {
                let f = minf(1.0, self.stop_rate * 6.0);
                let (a, b) = (self.stop_mem.left(self.stop_at as f32) * f, self.stop_mem.right(self.stop_at as f32) * f);
                l[i] += (a - l[i]) * self.stop_mix;
                r[i] += (b - r[i]) * self.stop_mix;
            }
        }
        if t[p::LIM_ON] > 0.5 {
            // look-ahead limiter: the gain falls before a peak arrives
            const LA: i32 = 64;
            let g = db_gain(q[p::LIM_GAIN] * 18.0);
            let mut lo = 1.0;
            let re = coef(4.0);
            let at = 1.0 - (-5.0 / LA as f32).exp();
            for i in 0..BL {
                let (a, b) = (l[i] * g, r[i] * g);
                self.lim_mem.put(a, b);
                let m = maxf(a.abs(), b.abs());
                let want = if m > 0.96 { 0.96 / m } else { 1.0 };
                self.lim_hold = if want < self.lim_want { LA } else { self.lim_hold - 1 };
                if want < self.lim_want || self.lim_hold <= 0 {
                    self.lim_want = want;
                }
                self.lim_env += (self.lim_want - self.lim_env) * if self.lim_want < self.lim_env { at } else { re };
                let k = (self.lim_mem.w.wrapping_sub(LA as u32) & Mem::MASK) as usize;
                l[i] = clampf(self.lim_mem.l[k] * self.lim_env, -0.985, 0.985);
                r[i] = clampf(self.lim_mem.r[k] * self.lim_env, -0.985, 0.985);
                lo = minf(lo, self.lim_env);
            }
            self.sh.reduction.set(-20.0 * lo.log10());
        } else {
            self.sh.reduction.set(0.0);
        }
    }
}

fn flush() {
    super::flush_denormals()
}
#[allow(clippy::too_many_arguments)]
fn chain(fx: &mut [Fx; SLOTS], e: &[f32; NP], t: &[f32; NP], c: &Clock, l: &mut Buf, r: &mut Buf, quiet: &mut usize, meters: &[F; SLOTS]) {
    if peak(l, r) > 1e-6 {
        *quiet = 0;
    } else if *quiet > SR * 8 / BL {
        return; // nothing in and the tail has gone
    }
    for (s, fx) in fx.iter_mut().enumerate() {
        let at = p::fx(s, 0);
        fx.run(&e[at..at + 10], &t[at..at + 10], c, l, r);
        meters[s].set(fx.meter);
    }
    *quiet = if peak(l, r) > 1e-5 { 0 } else { *quiet + 1 };
}
fn strip(u: &mut Bus, q: &[f32; NP], on: bool, l: &mut Buf, r: &mut Buf) {
    let g = if on { fader_gain(q[p::VOL]) } else { 0.0 };
    let (a, d) = (g * minf(1.0, 1.0 - q[p::PAN]), g * minf(1.0, 1.0 + q[p::PAN]));
    let (x, y) = ((a - u.gl) / BLF, (d - u.gr) / BLF);
    for i in 0..BL {
        u.gl += x;
        u.gr += y;
        l[i] *= u.gl;
        r[i] *= u.gr;
    }
}
