//! The polyphonic synth: two oscillators, sub, noise, FM and ring, high-pass plus main filter, two envelopes, two LFOs.
use super::dsp::*;
use super::filter::{Filter, HP12};
use super::osc::{Osc, Wave};

// What an LFO can move.
const D_PITCH: usize = 1;
const D_CUT: usize = 2;
const D_SHAPE_A: usize = 3;
const D_SHAPE_B: usize = 4;
const D_LEVEL: usize = 5;
const D_PAN: usize = 6;
const D_RES: usize = 7;
const D_FM: usize = 8;
const D_COUNT: usize = 9;

#[derive(Default)]
struct Lfo {
    ph: f64,
    held: f32,
    v: f32,
    r: Rng,
}
impl Lfo {
    /// `beat` is the song position, used when the LFO is locked to the tempo.
    fn step(&mut self, shape: i32, rate: f32, sync: bool, beat: f64) -> f32 {
        let was = self.ph;
        if sync {
            self.ph = beat / DIV[iround(rate * 11.0).clamp(0, 11) as usize] as f64;
        } else {
            self.ph += (lfo_hz(rate) * BLF / SRF) as f64;
        }
        self.ph -= self.ph.floor();
        if self.ph < was {
            self.held = self.r.bi();
        }
        let t = self.ph as f32;
        self.v = match shape {
            0 => fsin(t),
            1 => 1.0 - 4.0 * (frac(t + 0.25) - 0.5).abs(),
            2 => 1.0 - 2.0 * t,
            3 => 2.0 * t - 1.0,
            4 => {
                if t < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            5 => self.held,
            _ => self.v + (self.held - self.v) * 0.004 * (1.0 + rate * 20.0),
        };
        self.v
    }
}

#[derive(Clone)]
struct Voice {
    a: Osc,
    b: Osc,
    f: Filter,
    hp: Filter,
    amp: Adsr,
    fil: Adsr,
    note: f32,
    cur: f32,
    vel: f32,
    sub: f32,
    lev: f32,
    gl: f32,
    gr: f32,
    drift: f32,
    key: i32,
    gate: bool,
    /// Ends at once, however long its release is.
    cut: bool,
    age: u32,
}
impl Voice {
    fn release(&mut self) {
        self.gate = false;
        self.amp.off();
        self.fil.off();
    }
    fn idle(&self) -> bool {
        self.amp.st == Stage::Off
    }
}

pub struct Synth {
    v: [Voice; 8],
    rng: Rng,
    clock: u32,
    held: Vec<(i32, f32)>,
    last: f32,
    l1: Lfo,
    l2: Lfo,
}
impl Default for Synth {
    fn default() -> Self {
        let mut rng = Rng::default();
        let v = std::array::from_fn(|_| Voice {
            a: Osc::default(),
            b: Osc::default(),
            f: Filter::default(),
            hp: Filter::default(),
            amp: Adsr::default(),
            fil: Adsr::default(),
            note: 60.0,
            cur: 60.0,
            vel: 0.0,
            sub: 0.0,
            lev: 0.0,
            gl: 0.0,
            gr: 0.0,
            drift: rng.bi(),
            key: -1,
            gate: false,
                cut: false,
            age: 0,
        });
        Synth { v, rng, clock: 0, held: Vec::with_capacity(32), last: 60.0, l1: Lfo::default(), l2: Lfo { r: Rng(99), ..Lfo::default() } }
    }
}

impl Synth {
    pub fn idle(&self) -> bool {
        self.v.iter().all(Voice::idle)
    }
    pub fn sounding(&self) -> i32 {
        self.v.iter().filter(|o| !o.idle()).count() as i32
    }
    fn start(&mut self, i: usize, key: i32, vel: f32, mode: i32, slide: bool) {
        let o = &mut self.v[i];
        let idle = o.idle();
        o.key = key;
        o.note = key as f32;
        o.vel = vel;
        o.gate = true;
        o.cut = false;
        self.clock += 1;
        o.age = self.clock;
        if !slide && mode != 1 {
            o.cur = self.last;
        }
        self.last = key as f32;
        if idle {
            o.a.start(&mut self.rng);
            o.b.start(&mut self.rng);
            o.f.reset();
            o.hp.reset();
            o.sub = 0.0;
            o.lev = 0.0;
            o.fil.v = 0.0;
            o.drift = self.rng.bi();
        }
        if !slide || idle {
            o.amp.on();
            o.fil.on();
            if !slide {
                o.fil.v *= 0.3;
            }
        }
    }
    pub fn note_on(&mut self, key: i32, vel: f32, t: &[f32; NP]) {
        let mode = iround(t[p::MODE]);
        if mode != 0 {
            // mono retriggers, legato slides while keys overlap
            let over = !self.held.is_empty() && self.v[0].gate;
            if self.held.len() < 32 {
                self.held.push((key, vel));
            }
            for o in &mut self.v[1..] {
                if o.gate {
                    o.release();
                }
            }
            self.start(0, key, vel, mode, mode == 2 && over);
            return;
        }
        let v = &self.v;
        let mut b = (0..8).rev().find(|&i| v[i].key == key && v[i].gate).or_else(|| (0..8).find(|&i| v[i].idle()));
        if b.is_none() {
            for i in 0..8 {
                if !v[i].gate && b.is_none_or(|b: usize| v[i].amp.v < v[b].amp.v) {
                    b = Some(i);
                }
            }
        }
        if b.is_none() {
            for i in 0..8 {
                if b.is_none_or(|b: usize| v[i].age < v[b].age) {
                    b = Some(i);
                }
            }
        }
        let b = b.unwrap_or(0);
        self.start(b, key, vel, 0, false);
        if t[p::GLIDE] < 0.001 {
            self.v[b].cur = self.v[b].note;
        }
    }
    pub fn note_off(&mut self, key: i32, t: &[f32; NP]) {
        if iround(t[p::MODE]) != 0 {
            if let Some(i) = self.held.iter().rposition(|h| h.0 == key) {
                self.held.remove(i);
            }
            let o = &mut self.v[0];
            if o.key == key && o.gate {
                if let Some(h) = self.held.last() {
                    o.key = h.0;
                    o.note = h.0 as f32;
                    self.last = o.note;
                } else {
                    o.release();
                }
                return;
            }
        }
        for o in &mut self.v {
            if o.key == key && o.gate {
                o.release();
            }
        }
    }
    pub fn all_off(&mut self) {
        self.held.clear();
        self.v.iter_mut().for_each(Voice::release);
    }
    /// All sound off.
    pub fn cut(&mut self) {
        self.all_off();
        self.v.iter_mut().for_each(|o| o.cut = true);
    }

    /// Adds one block. `q` are the smoothed values, `t` the exact ones for switches.
    pub fn render(&mut self, q: &[f32; NP], t: &[f32; NP], beat: f64, out_l: &mut Buf, out_r: &mut Buf) {
        let mut md = [0.0f32; D_COUNT];
        for (l, o) in [(&mut self.l1, p::L1), (&mut self.l2, p::L2)] {
            md[iround(t[o + 4]) as usize % D_COUNT] += l.step(iround(t[o]), t[o + 1], t[o + 2] > 0.5, beat) * q[o + 3];
        }
        let whole = |i: usize| iround(t[i]);
        let glide = if t[p::GLIDE] < 0.001 { 1.0 } else { 1.0 - (-BLF / (SRF * 0.002 * 300f32.powf(t[p::GLIDE]))).exp() };
        let fm = clampf(q[p::FM] + maxf(0.0, md[D_FM]), 0.0, 1.0);
        let lvl = q[p::GAIN] * q[p::GAIN] * 1.3 * clampf(1.0 + md[D_LEVEL], 0.0, 2.0);
        let pan = clampf(md[D_PAN], -1.0, 1.0);
        let (sa, sb) = (p::A, p::B);
        let (la, lb) = (q[sa + p::LEVEL] * q[sa + p::LEVEL], q[sb + p::LEVEL] * q[sb + p::LEVEL]);
        let rg = q[p::RING];
        let use_b = lb > 1e-5 || fm > 0.001 || rg > 0.001;
        for o in &mut self.v {
            if o.idle() {
                continue;
            }
            let (mut al, mut ar, mut bl, mut br) = ([0.0; BL], [0.0; BL], [0.0; BL], [0.0; BL]);
            let (mut pm, mut l, mut r) = ([0.0; BL], [0.0; BL], [0.0; BL]);
            o.cur += (o.note - o.cur) * glide;
            let e = o.fil.step(q[p::FIL_A], q[p::FIL_D], q[p::FIL_S], q[p::FIL_R]);
            let a = o.amp.step(q[p::AMP_A], q[p::AMP_D], q[p::AMP_S], if o.cut { 0.0 } else { q[p::AMP_R] });
            let pitch = o.cur
                + md[D_PITCH] * md[D_PITCH] * if md[D_PITCH] < 0.0 { -12.0 } else { 12.0 }
                + q[p::ENV_PITCH] * q[p::ENV_PITCH].abs() * e * 36.0
                + o.drift * q[p::DRIFT] * 0.25;
            let hz = |s: usize, more: f32| note_hz(pitch + (whole(s + p::OCT) * 12) as f32 + whole(s + p::SEMI) as f32 + q[s + p::FINE] * 0.5 - more);
            let (ha, hb) = (hz(sa, 0.0), hz(sb, o.drift * q[p::DRIFT] * 0.1));
            let wave = |s: usize, m: f32, hz: f32| Wave {
                kind: whole(s),
                table: whole(s + p::WT),
                shape: q[s + p::SHAPE] + m * 0.5 + q[p::ENV_POS] * e,
                spread: q[s + p::SPREAD],
                width: q[p::WIDTH],
                hz,
            };
            if use_b {
                o.b.render(&wave(sb, md[D_SHAPE_B], hb), None, &mut bl, &mut br);
            }
            if fm > 0.001 {
                for i in 0..BL {
                    pm[i] = (bl[i] + br[i]) * fm * fm * 0.9;
                }
            }
            o.a.render(&wave(sa, md[D_SHAPE_A], ha), if fm > 0.001 { Some(&pm) } else { None }, &mut al, &mut ar);
            let sub = q[p::SUB] * q[p::SUB] * 0.9;
            let ns = q[p::NOISE] * q[p::NOISE] * 0.5;
            let si = note_hz(pitch - 12.0) / SRF;
            for i in 0..BL {
                o.sub += si;
                o.sub -= o.sub.floor();
                let c = sub * fsin(o.sub) + ns * self.rng.bi();
                l[i] = al[i] * la + bl[i] * lb + al[i] * bl[i] * rg + c;
                r[i] = ar[i] * la + br[i] * lb + ar[i] * br[i] * rg + c;
            }
            const OCTAVE: f32 = 0.1003433; // one octave on the cutoff knob
            let key = (o.cur - 60.0) / 12.0 * OCTAVE * q[p::F_KEY];
            let vf = (o.vel - 0.6) * q[p::VEL_FIL];
            let cut = q[p::CUT] + key + q[p::F_ENV] * e * (1.0 + maxf(0.0, vf)) * 0.75 + vf * 0.25 + md[D_CUT] * 0.5;
            if q[p::HP_CUT] > 0.002 {
                o.hp.run(HP12, cut_hz(q[p::HP_CUT] * 0.85), q[p::HP_RES], 0.0, &mut l, &mut r);
            }
            o.f.run(whole(p::F_TYPE), cut_hz(cut), q[p::RES] * 0.99 + md[D_RES] * 0.5 + maxf(0.0, vf) * 0.12, q[p::F_DRIVE], &mut l, &mut r);
            let g = a * (1.0 - q[p::VEL_AMP] + q[p::VEL_AMP] * o.vel) * lvl;
            let d = (g - o.lev) / BLF;
            let mut x = o.lev;
            o.lev = g;
            let (dl, dr) = ((minf(1.0, 1.0 - pan) - o.gl) / BLF, (minf(1.0, 1.0 + pan) - o.gr) / BLF);
            for i in 0..BL {
                x += d;
                o.gl += dl;
                o.gr += dr;
                out_l[i] += l[i] * x * o.gl;
                out_r[i] += r[i] * x * o.gr;
            }
        }
    }
}
