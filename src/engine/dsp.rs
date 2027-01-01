//! Shared constants, parameter numbering and small DSP helpers. The numbers are the same as in the Android app.

pub const SR: usize = 48000; // engine rate; the output converts if the device differs
pub const SRF: f32 = SR as f32;
pub const BL: usize = 32; // everything is computed in blocks of this many frames
pub const BLF: f32 = BL as f32;
pub const TRACKS: usize = 8;
pub const MASTER: usize = 8;
pub const RET_A: usize = 9;
pub const RET_B: usize = 10;
pub const BUSES: usize = 11;
pub const SCENES: usize = 16;
pub const PADS: usize = 16;
pub const SLOTS: usize = 4;
pub const NP: usize = 288;
pub const PPQ: i32 = 96;
pub const STEP: i32 = PPQ / 4;
pub const BAR: i32 = PPQ * 4;
pub const PI: f32 = std::f32::consts::PI;

pub type Buf = [f32; BL];

/// Parameter numbers inside a track, and those of the master's tape machine and limiter.
pub mod p {
    pub const A: usize = 0;
    pub const B: usize = 8;
    // offsets inside an oscillator
    pub const TYPE: usize = 0;
    pub const WT: usize = 1;
    pub const SHAPE: usize = 2;
    pub const SPREAD: usize = 3;
    pub const OCT: usize = 4;
    pub const SEMI: usize = 5;
    pub const FINE: usize = 6;
    pub const LEVEL: usize = 7;
    pub const SUB: usize = 16;
    pub const NOISE: usize = 17;
    pub const FM: usize = 18;
    pub const RING: usize = 19;
    pub const F_TYPE: usize = 20;
    pub const CUT: usize = 21;
    pub const RES: usize = 22;
    pub const F_DRIVE: usize = 23;
    pub const F_ENV: usize = 24;
    pub const F_KEY: usize = 25;
    pub const AMP_A: usize = 26;
    pub const AMP_D: usize = 27;
    pub const AMP_S: usize = 28;
    pub const AMP_R: usize = 29;
    pub const FIL_A: usize = 30;
    pub const FIL_D: usize = 31;
    pub const FIL_S: usize = 32;
    pub const FIL_R: usize = 33;
    /// Each LFO: shape, rate, sync, depth, target.
    pub const L1: usize = 34;
    pub const L2: usize = 39;
    pub const MODE: usize = 44;
    pub const GLIDE: usize = 45;
    pub const WIDTH: usize = 46;
    pub const VEL_AMP: usize = 47;
    pub const VEL_FIL: usize = 48;
    pub const ENV_POS: usize = 49;
    pub const ENV_PITCH: usize = 50;
    pub const DRIFT: usize = 51;
    pub const GAIN: usize = 52;
    pub const ARP_ON: usize = 53;
    pub const ARP_MODE: usize = 54;
    pub const ARP_RATE: usize = 55;
    pub const ARP_OCT: usize = 56;
    pub const ARP_GATE: usize = 57;
    pub const HP_CUT: usize = 58;
    pub const HP_RES: usize = 59;
    pub const T_TYPE: usize = 63;
    pub const VOL: usize = 64;
    pub const PAN: usize = 65;
    pub const SEND_A: usize = 66;
    pub const SEND_B: usize = 67;
    pub const MUTE: usize = 68;
    pub const SOLO: usize = 69;
    /// Four slots of type, on, and eight values.
    pub const FX: usize = 72;
    /// Sixteen pads of model, tune, decay, tone, snap, drive, level, pan, filter, choke.
    pub const DRUM: usize = 128;

    pub const T_DRIVE: usize = 0;
    pub const T_BIAS: usize = 1;
    pub const T_WOW: usize = 2;
    pub const T_FLUTTER: usize = 3;
    pub const T_HISS: usize = 4;
    pub const T_AGE: usize = 5;
    pub const T_SPEED: usize = 6;
    pub const T_MIX: usize = 7;
    pub const T_ON: usize = 8;
    pub const T_STOP: usize = 9;
    pub const LIM_ON: usize = 10;
    pub const LIM_GAIN: usize = 11;

    pub const D_MODEL: usize = 0;
    pub const D_TUNE: usize = 1;
    pub const D_DECAY: usize = 2;
    pub const D_TONE: usize = 3;
    pub const D_SNAP: usize = 4;
    pub const D_DRIVE: usize = 5;
    pub const D_LEVEL: usize = 6;
    pub const D_PAN: usize = 7;
    pub const D_FILTER: usize = 8;
    pub const D_CHOKE: usize = 9;
    pub const D_SIZE: usize = 10;

    pub const fn fx(slot: usize, i: usize) -> usize {
        FX + slot * 10 + i
    }
    pub const fn drum(pad: usize, i: usize) -> usize {
        DRUM + pad * 10 + i
    }
}

#[inline(always)]
pub fn clampf(x: f32, a: f32, b: f32) -> f32 {
    if x < a {
        a
    } else if x > b {
        b
    } else {
        x
    }
}
#[inline(always)]
pub fn maxf(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}
#[inline(always)]
pub fn minf(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}
pub fn cut_hz(x: f32) -> f32 {
    20.0 * 1000f32.powf(clampf(x, 0.0, 1.0))
}
pub fn attack_sec(x: f32) -> f32 {
    0.001 * 10000f32.powf(x)
}
pub fn decay_sec(x: f32) -> f32 {
    0.005 * 3000f32.powf(x)
}
pub fn lfo_hz(x: f32) -> f32 {
    0.05 * 600f32.powf(x)
}
pub fn fader_gain(v: f32) -> f32 {
    2.0 * v * v * v
}
pub fn db_gain(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}
pub fn note_hz(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}
#[inline(always)]
pub fn iround(x: f32) -> i32 {
    x.round_ties_even() as i32
}
#[inline(always)]
pub fn frac(x: f32) -> f32 {
    x - x.floor()
}

/// Lengths in beats that tempo-locked effects, LFOs and the arpeggiator choose from.
pub const DIV: [f32; 12] = [16.0, 8.0, 4.0, 2.0, 1.5, 1.0, 0.75, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];
pub fn div_beats(v: f32) -> f32 {
    DIV[iround(v).clamp(0, 11) as usize]
}

/// sin(2*pi*t) for any t, good to about 0.0005.
#[inline(always)]
pub fn fsin(t: f32) -> f32 {
    let x = t - t.floor() - 0.5;
    let z = x * x;
    -x * (6.283185 - z * (41.341702 - z * (81.605249 - z * (76.705860 - z * (42.058694 - z * 15.094643)))))
}
/// tanh-like curve, exact at 0 and limited to +-1.
#[inline(always)]
pub fn ftanh(x: f32) -> f32 {
    let x = clampf(x, -3.0, 3.0);
    let z = x * x;
    x * (27.0 + z) / (27.0 + 9.0 * z)
}

#[derive(Clone)]
pub struct Rng(pub u32);
impl Default for Rng {
    fn default() -> Self {
        Rng(0x1234567)
    }
}
impl Rng {
    #[inline(always)]
    pub fn uni(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 * (1.0 / 16777216.0)
    }
    #[inline(always)]
    pub fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
}

/// How much a one-pole low-pass at this frequency moves per frame.
pub fn coef(hz: f32) -> f32 {
    1.0 - (-2.0 * PI * hz / SRF).exp()
}
/// One-pole high-pass.
#[derive(Clone, Default)]
pub struct Pole(f32);
impl Pole {
    #[inline(always)]
    pub fn hp(&mut self, x: f32, c: f32) -> f32 {
        self.0 += (x - self.0) * c;
        x - self.0
    }
}

/// Standard second-order section.
#[derive(Clone)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
}
impl Default for Biquad {
    fn default() -> Self {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, x1: 0.0, x2: 0.0 }
    }
}
impl Biquad {
    #[inline(always)]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.x1;
        self.x1 = self.b1 * x - self.a1 * y + self.x2;
        self.x2 = self.b2 * x - self.a2 * y;
        y
    }
    /// Takes over the settings of another section, not its state.
    pub fn copy(&mut self, o: &Biquad) {
        (self.b0, self.b1, self.b2, self.a1, self.a2) = (o.b0, o.b1, o.b2, o.a1, o.a2);
    }
    fn norm(&mut self, a0: f32) {
        self.b0 /= a0;
        self.b1 /= a0;
        self.b2 /= a0;
        self.a1 /= a0;
        self.a2 /= a0;
    }
    pub fn peak(&mut self, hz: f32, q: f32, db: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * PI * hz / SRF;
        let c = w.cos();
        let al = w.sin() / (2.0 * q);
        self.b0 = 1.0 + al * a;
        self.b1 = -2.0 * c;
        self.b2 = 1.0 - al * a;
        self.a1 = self.b1;
        self.a2 = 1.0 - al / a;
        self.norm(1.0 + al / a);
    }
    pub fn shelf(&mut self, hz: f32, db: f32, high: bool) {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * PI * hz / SRF;
        let k = if high { -1.0 } else { 1.0 };
        let c = w.cos() * k;
        let s = w.sin() * 0.7071 * 2.0 * a.sqrt();
        self.b0 = a * ((a + 1.0) - (a - 1.0) * c + s);
        self.b1 = k * 2.0 * a * ((a - 1.0) - (a + 1.0) * c);
        self.b2 = a * ((a + 1.0) - (a - 1.0) * c - s);
        self.a1 = k * -2.0 * ((a - 1.0) + (a + 1.0) * c);
        self.a2 = (a + 1.0) + (a - 1.0) * c - s;
        self.norm((a + 1.0) + (a - 1.0) * c + s);
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Stage {
    #[default]
    Off,
    Attack,
    Decay,
    Release,
}
/// Exponential ADSR, advanced one block at a time and ramped in between.
#[derive(Clone, Default)]
pub struct Adsr {
    pub st: Stage,
    pub v: f32,
}
impl Adsr {
    pub fn on(&mut self) {
        self.st = Stage::Attack;
    }
    pub fn off(&mut self) {
        if self.st != Stage::Off {
            self.st = Stage::Release;
        }
    }
    pub fn step(&mut self, a: f32, d: f32, s: f32, r: f32) -> f32 {
        let k = |sec: f32| 1.0 - (-BLF / (SRF * maxf(sec, 0.0005))).exp();
        match self.st {
            Stage::Off => self.v = 0.0,
            Stage::Attack => {
                self.v += (1.3 - self.v) * k(attack_sec(a) * 0.68);
                if self.v >= 1.0 {
                    self.v = 1.0;
                    self.st = Stage::Decay;
                }
            }
            Stage::Decay => self.v += (s - self.v) * k(decay_sec(d) * 0.33),
            Stage::Release => {
                self.v += (-0.001 - self.v) * k(decay_sec(r) * 0.33);
                if self.v <= 0.0 {
                    self.v = 0.0;
                    self.st = Stage::Off;
                }
            }
        }
        self.v
    }
}
