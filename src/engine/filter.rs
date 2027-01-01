//! The filter section. Every model is solved without a delay in the feedback loop, so tuning holds up to high cutoffs.
use super::dsp::*;
use std::sync::LazyLock;

pub const LP12: i32 = 0;
pub const LP24: i32 = 1;
pub const HP12: i32 = 2;
pub const HP24: i32 = 3;
pub const BP: i32 = 4;
pub const LADDER: i32 = 6;
pub const JP12: i32 = 7;
pub const JP24: i32 = 8;
pub const JPBP: i32 = 9;
pub const JPHP: i32 = 10;
pub const ACID: i32 = 11;

/// State-variable core. Returns low, band and high.
#[derive(Clone, Default)]
pub struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    #[inline(always)]
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let hp = (x - (g + k) * self.a - self.b) / (1.0 + g * (g + k));
        let bp = g * hp + self.a;
        self.a = g * hp + bp;
        let lp = g * bp + self.b;
        self.b = g * bp + lp;
        (lp, bp, hp)
    }
}

#[derive(Clone, Default)]
struct Ch {
    s1: Svf,
    s2: Svf,
    z: [f32; 4],
    hz: f32,
}

/// Stereo multi-model filter.
#[derive(Clone)]
pub struct Filter {
    c: [Ch; 2],
    g0: f32,
    k0: f32,
}
impl Default for Filter {
    fn default() -> Self {
        Filter { c: Default::default(), g0: -1.0, k0: 0.0 }
    }
}

struct Drive {
    res: f32,
    amount: f32,
    pre: f32,
    post: f32,
}

impl Filter {
    pub fn reset(&mut self) {
        self.c = Default::default();
        self.g0 = -1.0;
    }
    /// `hz` cutoff, `res` 0..1, `drive` 0..1. Cutoff and resonance glide over the block.
    pub fn run(&mut self, kind: i32, hz: f32, res: f32, drive: f32, l: &mut Buf, r: &mut Buf) {
        let res = clampf(res, 0.0, 1.0);
        let tune = if kind == ACID { 1.41421 } else { 1.0 }; // the diode ladder rings at 0.707 of its pole frequency
        let g = (PI * clampf(hz * tune, 16.0, 21500.0) / SRF).tan();
        let k = match kind {
            LADDER => res * 4.3,
            ACID => res * 18.2,
            _ => 2.0 - 1.97 * res.sqrt(),
        };
        if self.g0 < 0.0 {
            self.g0 = g;
            self.k0 = k;
        }
        let pre = 1.0 + drive * drive * 11.0;
        let d = Drive { res, amount: drive, pre, post: 1.0 / pre.sqrt() };
        const Q: usize = 8;
        for o in (0..BL).step_by(Q) {
            let u = (o + Q) as f32 / BLF;
            let gg = self.g0 + (g - self.g0) * u;
            let kk = self.k0 + (k - self.k0) * u;
            chunk(kind, &mut self.c[0], gg, kk, &d, &mut l[o..o + Q]);
            chunk(kind, &mut self.c[1], gg, kk, &d, &mut r[o..o + Q]);
        }
        self.g0 = g;
        self.k0 = k;
    }
}

fn chunk(kind: i32, s: &mut Ch, g: f32, k: f32, d: &Drive, x: &mut [f32]) {
    let (pre, post) = (d.pre, d.post);
    match kind {
        LADDER => {
            // four equal poles, saturating input, feedback around all of them
            let gg = g / (1.0 + g);
            let q = 1.0 / (1.0 + g);
            let g2 = gg * gg;
            let dd = 1.0 / (1.0 + k * g2 * g2);
            let comp = 1.0 + k * 0.35;
            for x in x {
                let sum = q * (g2 * gg * s.z[0] + g2 * s.z[1] + gg * s.z[2] + s.z[3]);
                let mut y = *x * pre * comp;
                y = ftanh((y - k * sum) * dd);
                for z in &mut s.z {
                    let v = (y - *z) * gg;
                    y = v + *z;
                    *z = y + v;
                }
                *x = y * post * 1.1;
            }
        }
        ACID => {
            // diode ladder: coupled stages, half-size first capacitor; oscillates at k = 17
            static HC: LazyLock<f32> = LazyLock::new(|| coef(40.0));
            let hc = *HC;
            let h2 = g * 0.5;
            let a4 = h2 / (1.0 + g);
            let q4 = 1.0 / (1.0 + g);
            let q3 = 1.0 / (1.0 + g - h2 * a4);
            let a3 = h2 * q3;
            let q2 = 1.0 / (1.0 + g - h2 * a3);
            let a2 = h2 * q2;
            let q1 = 1.0 / (1.0 + g - g * a2);
            let pu = g * q1 * a2 * a3 * a4;
            let comp = 1.0 + k * 0.28;
            for x in x {
                let b4 = s.z[3] * q4;
                let b3 = (s.z[2] + h2 * b4) * q3;
                let b2 = (s.z[1] + h2 * b3) * q2;
                let b1 = (s.z[0] + g * b2) * q1;
                let qv = ((b1 * a2 + b2) * a3 + b3) * a4 + b4;
                let inp = *x * pre * comp;
                let y4 = (pu * inp + qv) / (1.0 + k * pu);
                let u = ftanh((inp - k * y4) * 0.8) * 1.25;
                let y1 = g * q1 * u + b1;
                let y2 = a2 * y1 + b2;
                let y3 = a3 * y2 + b3;
                let y4 = a4 * y3 + b4;
                s.z[0] = 2.0 * y1 - s.z[0];
                s.z[1] = 2.0 * y2 - s.z[1];
                s.z[2] = 2.0 * y3 - s.z[2];
                s.z[3] = 2.0 * y4 - s.z[3];
                s.hz += (y4 - s.hz) * hc;
                *x = ftanh((y4 - s.hz) * 1.4) * post * 1.1;
            }
        }
        JP12 | JP24 | JPBP | JPHP => {
            // clean first stage, all resonance in the second, which is limited so it screams without exploding; level dips as it rings
            let cut = 1.0 / (1.0 + d.res * 0.9);
            for x in x {
                let mut v = *x * pre;
                if d.amount > 0.001 {
                    v = ftanh(v);
                }
                if kind != JP12 {
                    let (l, b, h) = s.s1.run(v, g, 1.42);
                    v = match kind {
                        JPHP => h,
                        JPBP => b * 1.4,
                        _ => l,
                    };
                }
                v *= cut;
                s.s2.a = clampf(s.s2.a, -1.6, 1.6);
                let (l, b, h) = s.s2.run(v, g, maxf(k, 0.035));
                *x = match kind {
                    JPHP => h,
                    JPBP => b,
                    _ => l,
                } * post
                    * 1.15;
            }
        }
        _ => {
            let two = kind == LP24 || kind == HP24;
            for x in x {
                let mut v = *x * pre;
                if d.amount > 0.001 {
                    v = ftanh(v);
                }
                s.s2.a = clampf(s.s2.a, -3.0, 3.0);
                if two {
                    let (l, _, h) = s.s1.run(v, g, 1.3);
                    v = if kind == HP24 { h } else { l };
                }
                let (l, b, h) = s.s2.run(v, g, k);
                *x = match kind {
                    LP12 | LP24 => l,
                    HP12 | HP24 => h,
                    BP => b * maxf(k, 0.3),
                    _ => l + h,
                } * post;
            }
        }
    }
}
