//! Insert effects. Any slot can hold any of them; a slot owns one block of memory that whichever effect is loaded uses.
use super::dsp::*;
use super::filter::Filter;
use std::sync::LazyLock;

pub const NONE: i32 = 0;
pub const COUNT: i32 = 16;
const FLANGER: i32 = 6;

#[derive(Clone, Copy)]
pub struct Clock {
    pub beat: f64,
    pub bpm: f32,
    pub play: bool,
}

/// Stereo delay memory.
pub struct Mem {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub w: u32,
}
impl Default for Mem {
    fn default() -> Self {
        Mem { l: vec![0.0; Mem::N], r: vec![0.0; Mem::N], w: 0 }
    }
}
impl Mem {
    pub const N: usize = 1 << 17;
    pub const MASK: u32 = Mem::N as u32 - 1;
    fn clear(&mut self) {
        self.l.fill(0.0);
        self.r.fill(0.0);
        self.w = 0;
    }
    #[inline(always)]
    pub fn put(&mut self, a: f32, b: f32) {
        self.w = (self.w + 1) & Self::MASK;
        self.l[self.w as usize] = a;
        self.r[self.w as usize] = b;
    }
    #[inline(always)]
    fn at(d: &[f32], w: u32, back: f32) -> f32 {
        let f = back.floor();
        let x = back - f;
        let i = w.wrapping_sub(f as u32) & Self::MASK;
        let (a, b) = (d[i as usize], d[(i.wrapping_sub(1) & Self::MASK) as usize]);
        a + (b - a) * x
    }
    #[inline(always)]
    pub fn left(&self, back: f32) -> f32 {
        Self::at(&self.l, self.w, back)
    }
    #[inline(always)]
    pub fn right(&self, back: f32) -> f32 {
        Self::at(&self.r, self.w, back)
    }
}

/// One-pole settings that never change.
struct Fixed {
    emphasis: f32,
    dc12: f32,
    dc15: f32,
    echo_low: f32,
}
static FIXED: LazyLock<Fixed> = LazyLock::new(|| Fixed { emphasis: coef(3200.0), dc12: coef(12.0), dc15: coef(15.0), echo_low: coef(140.0) });

/// Tape machine: magnetic saturation with memory, head bump, treble loss, wow, flutter and hiss.
pub struct Tape {
    m: [f32; 2],
    wow: f32,
    flu: f32,
    drift: f32,
    em: [f32; 2],
    de: [f32; 2],
    loss_l: [f32; 2],
    loss_r: [f32; 2],
    drop: f32,
    drop_to: f32,
    bump: [Biquad; 2],
    speed: i32,
    r: Rng,
    dc: [Pole; 2],
}
impl Default for Tape {
    fn default() -> Self {
        Tape {
            m: [0.0; 2],
            wow: 0.0,
            flu: 0.0,
            drift: 0.0,
            em: [0.0; 2],
            de: [0.0; 2],
            loss_l: [0.0; 2],
            loss_r: [0.0; 2],
            drop: 1.0,
            drop_to: 1.0,
            bump: Default::default(),
            speed: -1,
            r: Rng::default(),
            dc: Default::default(),
        }
    }
}
impl Tape {
    pub fn run(&mut self, q: &[f32], speed: i32, mem: &mut Mem, l: &mut Buf, r: &mut Buf) {
        let sp = speed.clamp(0, 2);
        if sp != self.speed {
            self.speed = sp;
            self.bump[0].peak([55.0, 85.0, 120.0][sp as usize], 0.9, 2.6);
            let b = self.bump[0].clone();
            self.bump[1].copy(&b);
        }
        let dr = 1.0 + q[0] * q[0] * 9.0;
        let bias = 0.15 + q[1] * 0.55;
        let post = 1.0 / dr.powf(0.55);
        let (age, mix) = (q[5], q[7]);
        let hiss = q[4] * q[4] * 0.02 * [1.5, 1.0, 0.6][sp as usize];
        let loss = coef([9000.0, 15000.0, 21000.0][sp as usize] * (1.0 - age * 0.78) * (0.75 + q[1] * 0.5));
        let we = q[2] * q[2] * 190.0;
        let fl = q[3] * q[3] * 22.0;
        let (e, dc) = (FIXED.emphasis, FIXED.dc12);
        if self.r.uni() < 0.0006 * age * age {
            self.drop_to = 1.0 - age * 0.7 * self.r.uni();
        } else if self.r.uni() < 0.02 {
            self.drop_to = 1.0;
        }
        let h = 0.35 * (1.0 - bias);
        for i in 0..BL {
            let (x, y) = (l[i], r[i]);
            // treble is boosted going on to the tape and cut coming off, so it saturates first
            self.em[0] += (x - self.em[0]) * e;
            self.em[1] += (y - self.em[1]) * e;
            let a = (x + (x - self.em[0]) * 0.8) * dr;
            let b = (y + (y - self.em[1]) * 0.8) * dr;
            // each sample is magnetised partly by what came before (hysteresis); more bias means a more even recording
            self.m[0] = ftanh(a + h * self.m[0] * 1.6 + 0.04 * (1.0 - bias));
            self.m[1] = ftanh(b + h * self.m[1] * 1.6 + 0.04 * (1.0 - bias));
            let (a, b) = (self.m[0] * post, self.m[1] * post);
            self.de[0] += (a - self.de[0]) * e;
            self.de[1] += (b - self.de[1]) * e;
            let a = self.de[0] + (a - self.de[0]) * 0.5556;
            let b = self.de[1] + (b - self.de[1]) * 0.5556;
            let a = self.dc[0].hp(self.bump[0].run(a), dc);
            let b = self.dc[1].hp(self.bump[1].run(b), dc);
            mem.put(a, b);
            self.wow += 0.55 / SRF;
            self.wow -= self.wow.floor();
            self.flu += 8.3 / SRF;
            self.flu -= self.flu.floor();
            self.drift += (self.r.bi() - self.drift) * 0.0004;
            let d = 4.0 + we * (1.1 + fsin(self.wow) * 0.7 + fsin(self.wow * 2.0) * 0.2 + self.drift * 8.0) + fl * (1.1 + fsin(self.flu) + 0.4 * fsin(self.flu * 3.0));
            let d = maxf(d, 1.0);
            let (a, b) = (mem.left(d), mem.right(d + age * 1.5));
            self.loss_l[0] += (a - self.loss_l[0]) * loss;
            self.loss_l[1] += (self.loss_l[0] - self.loss_l[1]) * loss;
            self.loss_r[0] += (b - self.loss_r[0]) * loss;
            self.loss_r[1] += (self.loss_r[0] - self.loss_r[1]) * loss;
            self.drop += (self.drop_to - self.drop) * 0.0008;
            let a = self.loss_l[1] * self.drop + self.r.bi() * hiss;
            let b = self.loss_r[1] * self.drop + self.r.bi() * hiss;
            l[i] += (a - l[i]) * mix;
            r[i] += (b - r[i]) * mix;
        }
    }
}

#[derive(Default)]
pub struct Fx {
    m: Mem,
    tape: Tape,
    filt: Filter,
    q: [[Biquad; 3]; 2],
    kind: i32,
    s: [f32; 16],
    ap: [[f32; 12]; 2],
    damp: [f32; 8],
    glide: f32,
    ph: f32,
    ph2: f32,
    rng: Rng,
    rw: u32,
    /// Gain reduction or movement, for the display.
    pub meter: f32,
}

/// Times longer than the memory are halved, which keeps them on the beat.
fn fit(mut t: f32) -> f32 {
    while t > (Mem::N - 4000) as f32 {
        t *= 0.5;
    }
    maxf(t, 64.0)
}
/// How much dry and wet sound a mix setting means: both are full in the middle.
fn blend(mix: f32) -> (f32, f32) {
    (minf(1.0, 2.0 - 2.0 * mix), minf(1.0, 2.0 * mix))
}
fn bend(k: i32, x: f32) -> f32 {
    match k {
        0 => ftanh(x),
        1 => {
            if x > 0.0 {
                ftanh(x)
            } else {
                ftanh(x * 0.6) * 1.2
            }
        }
        2 => clampf(x, -1.0, 1.0),
        3 => fsin(x * 0.25),
        _ => (if x < 0.0 { -1.0 } else { 1.0 }) * (1.0 - (-x.abs() * 2.5).exp()) * (0.85 + 0.15 * fsin(x)),
    }
}

impl Fx {
    /// `p0` smoothed and `t0` exact values of this slot, starting at its type.
    pub fn run(&mut self, p0: &[f32], t0: &[f32], c: &Clock, l: &mut Buf, r: &mut Buf) {
        let want = if t0[1] > 0.5 { iround(t0[0]).clamp(0, COUNT - 1) } else { NONE };
        if want != self.kind {
            self.kind = want;
            if want != NONE {
                self.m.clear();
                self.tape = Tape::default();
                self.filt.reset();
                self.q = Default::default();
                self.s = [0.0; 16];
                self.ap = [[0.0; 12]; 2];
                self.damp = [0.0; 8];
                self.glide = 0.0;
                self.rw = 0;
            }
            self.meter = 0.0;
        }
        let (q, t) = (&p0[2..10], &t0[2..10]);
        let sec = 60.0 / maxf(20.0, c.bpm);
        match self.kind {
            NONE => {}
            1 => self.eq(q, l, r),
            2 => self.comp(q, l, r),
            3 => self.drive(q, t, l, r),
            4 => self.crush(q, l, r),
            5 | 6 => self.chorus(q, l, r),
            7 => self.phaser(q, t, l, r),
            8 => self.delay(q, t, sec, l, r),
            9 => self.echo(q, t, sec, l, r),
            10 => self.reverb(q, l, r),
            11 => self.tape.run(q, iround(t[6]), &mut self.m, l, r),
            12 => self.filter(q, t, c, l, r),
            13 => {
                let b = c.beat / div_beats(t[1]) as f64;
                let x = (b - b.floor()) as f32;
                let g = if c.play { 1.0 - q[0] * (1.0 - clampf(x / (0.1 + q[2] * 0.9), 0.0, 1.0)).powf(0.6 + q[3] * 3.0) } else { 1.0 };
                self.gain(g, g, l, r);
                self.meter = 1.0 - g;
            }
            14 => {
                let mut b = c.beat / div_beats(t[0]) as f64;
                if !c.play {
                    self.ph = frac(self.ph + BLF / (SRF * sec * div_beats(t[0])));
                    b = self.ph as f64;
                }
                let w = |x: f32| {
                    let x = frac(x);
                    let y = 0.5 + 0.5 * fsin(x + 0.25);
                    let z = if x < 0.5 { 1.0 } else { 0.0 };
                    1.0 - q[1] * (1.0 - (y + (z - y) * q[2]))
                };
                let at = (b - b.floor()) as f32;
                let a = w(at);
                self.gain(a, w(at + q[3] * 0.5), l, r);
                self.meter = 1.0 - a;
            }
            _ => {
                let w = q[0] * 2.0;
                let lo = coef(20.0 + q[1] * q[1] * 500.0);
                for i in 0..BL {
                    let mid = (l[i] + r[i]) * 0.5;
                    let mut sd = (l[i] - r[i]) * 0.5;
                    self.s[0] += (sd - self.s[0]) * lo;
                    if q[1] > 0.01 {
                        sd -= self.s[0];
                    }
                    self.m.put(mid, 0.0);
                    let h = self.m.left(480.0) * q[2] * 0.5;
                    sd = sd * w + h;
                    l[i] = mid + sd;
                    r[i] = mid - sd;
                }
            }
        }
    }
    fn gain(&mut self, a: f32, b: f32, l: &mut Buf, r: &mut Buf) {
        let s = &mut self.s;
        if s[15] == 0.0 {
            s[13] = 1.0;
            s[14] = 1.0;
            s[15] = 1.0;
        }
        let (x, y) = ((a - s[13]) / BLF, (b - s[14]) / BLF);
        for i in 0..BL {
            s[13] += x;
            s[14] += y;
            l[i] *= s[13];
            r[i] *= s[14];
        }
    }
    fn eq(&mut self, q: &[f32], l: &mut Buf, r: &mut Buf) {
        if self.s[..7].iter().zip(q).any(|(a, b)| a.to_bits() != b.to_bits()) {
            self.s[..7].copy_from_slice(&q[..7]);
            let [a, b] = &mut self.q;
            a[0].shelf(30.0 * 20f32.powf(q[1]), q[0] * 18.0, false);
            a[1].peak(150.0 * 50f32.powf(q[3]), 0.4 + q[4] * q[4] * 7.0, q[2] * 18.0);
            a[2].shelf(1500.0 * 9f32.powf(q[6]), q[5] * 18.0, true);
            for i in 0..3 {
                b[i].copy(&a[i]);
            }
        }
        let g = db_gain(q[7] * 18.0);
        for i in 0..BL {
            let (mut a, mut b) = (l[i], r[i]);
            for k in 0..3 {
                a = self.q[0][k].run(a);
                b = self.q[1][k].run(b);
            }
            l[i] = a * g;
            r[i] = b * g;
        }
    }
    fn comp(&mut self, q: &[f32], l: &mut Buf, r: &mut Buf) {
        let th = -48.0 * q[0];
        let ra = 1.0 - 1.0 / (1.0 + q[1] * q[1] * 19.0);
        let at = coef(1.0 / (2.0 * PI * (0.0002 + q[2] * q[2] * 0.1)));
        let re = coef(1.0 / (2.0 * PI * (0.02 + q[3] * q[3])));
        let mk = db_gain(q[4] * 24.0);
        const K: f32 = 6.0;
        for i in 0..BL {
            let pk = maxf(l[i].abs(), r[i].abs());
            let o = 20.0 * (pk + 1e-6).log10() - th;
            let red = if o < -K / 2.0 {
                0.0
            } else if o > K / 2.0 {
                o * ra
            } else {
                (o + K / 2.0) * (o + K / 2.0) / (2.0 * K) * ra
            };
            self.s[0] += (red - self.s[0]) * if red > self.s[0] { at } else { re };
            let g = 10f32.powf(-self.s[0] * 0.05) * mk;
            l[i] *= 1.0 + (g - 1.0) * q[5];
            r[i] *= 1.0 + (g - 1.0) * q[5];
        }
        self.meter = clampf(self.s[0] / 24.0, 0.0, 1.0);
    }
    fn drive(&mut self, q: &[f32], t: &[f32], l: &mut Buf, r: &mut Buf) {
        let k = iround(t[0]);
        let g = 1.0 + q[1] * q[1] * 40.0;
        let o = q[3] * q[3] * 2.0 / g.powf(0.3);
        let c = coef(600.0 * 30f32.powf(q[2]));
        let dc = FIXED.dc15;
        let s = &mut self.s;
        for (ch, d) in [l, r].into_iter().enumerate() {
            for d in d {
                let x = *d;
                let inp = x * g;
                let y = (bend(k, (s[ch] + inp) * 0.5) + bend(k, inp)) * 0.5;
                s[ch] = inp;
                s[2 + ch] += (y - s[2 + ch]) * c;
                let mut y = s[2 + ch];
                s[4 + ch] += (y - s[4 + ch]) * dc;
                y -= s[4 + ch];
                *d = x + (y * o - x) * q[4];
            }
        }
    }
    fn crush(&mut self, q: &[f32], l: &mut Buf, r: &mut Buf) {
        let lv = 2f32.powf(1.0 + (1.0 - q[0]) * 14.0);
        let st = 1.0 / (1.0 + q[1] * q[1] * 60.0);
        let c = coef(800.0 * 25f32.powf(q[3]));
        let s = &mut self.s;
        for i in 0..BL {
            s[0] += st * (1.0 + self.rng.bi() * q[2] * 0.8);
            if s[0] >= 1.0 {
                s[0] -= s[0].floor();
                s[1] = (l[i] * lv + 0.5).floor() / lv;
                s[2] = (r[i] * lv + 0.5).floor() / lv;
            }
            s[3] += (s[1] - s[3]) * c;
            s[4] += (s[2] - s[4]) * c;
            l[i] += (s[3] - l[i]) * q[4];
            r[i] += (s[4] - r[i]) * q[4];
        }
    }
    fn chorus(&mut self, q: &[f32], l: &mut Buf, r: &mut Buf) {
        let f = self.kind == FLANGER;
        let inc = (if f { 0.03 } else { 0.1 }) * 100f32.powf(q[0]) / SRF;
        let dep = q[1] * if f { 200.0 } else { 330.0 };
        let base = if f { 20.0 + q[3] * 240.0 } else { 420.0 + q[3] * 500.0 };
        let fb = q[2] * if f { 0.93 } else { 0.6 };
        let w = q[4];
        for i in 0..BL {
            self.ph += inc;
            self.ph -= self.ph.floor();
            let ph = self.ph;
            self.m.put(l[i] + self.s[0] * fb, r[i] + self.s[1] * fb);
            let (mut a, mut b) = (0.0, 0.0);
            if f {
                a = self.m.left(base + dep * (1.0 + fsin(ph)));
                b = self.m.right(base + dep * (1.0 + fsin(ph + 0.25)));
            } else {
                for v in 0..3 {
                    a += self.m.left(base + dep * (1.0 + fsin(ph + v as f32 / 3.0)));
                    b += self.m.right(base + dep * (1.0 + fsin(ph + v as f32 / 3.0 + 0.17)));
                }
                a *= 0.45;
                b *= 0.45;
            }
            self.s[0] = ftanh(a);
            self.s[1] = ftanh(b);
            if f {
                l[i] = (l[i] + a * w) / (1.0 + w * 0.4);
                r[i] = (r[i] + b * w) / (1.0 + w * 0.4);
            } else {
                l[i] = l[i] * (1.0 - w * 0.4) + a * w;
                r[i] = r[i] * (1.0 - w * 0.4) + b * w;
            }
        }
    }
    fn phaser(&mut self, q: &[f32], t: &[f32], l: &mut Buf, r: &mut Buf) {
        let n = 4 + 2 * iround(t[4]).clamp(0, 4) as usize;
        self.ph += lfo_hz(q[0] * 0.7) * BLF / SRF;
        self.ph -= self.ph.floor();
        for (c, d) in [l, r].into_iter().enumerate() {
            let g = (PI * clampf(200.0 * 30f32.powf(clampf(q[3] + fsin(self.ph + c as f32 * 0.2) * q[1] * 0.4, 0.0, 1.0)), 30.0, 15000.0) / SRF).tan();
            let k = (g - 1.0) / (g + 1.0);
            for d in d {
                let x = *d;
                let mut y = x + self.s[c] * q[2] * 0.9;
                for ap in &mut self.ap[c][..n] {
                    let o = k * y + *ap;
                    *ap = y - k * o;
                    y = o;
                }
                self.s[c] = ftanh(y);
                *d = x + (y - x) * q[5] * 0.5 + y * q[5] * 0.1;
            }
        }
    }
    fn delay(&mut self, q: &[f32], t: &[f32], sec: f32, l: &mut Buf, r: &mut Buf) {
        let time = fit(div_beats(t[0]) * sec * SRF);
        let fb = q[1] * 1.02;
        let hi = coef(500.0 * 36f32.powf(q[2]));
        let lo = coef(20.0 * 60f32.powf(q[3]));
        let pp = t[4] > 0.5;
        if self.glide == 0.0 {
            self.glide = time;
        }
        let inc = 0.6 / SRF;
        let (dry, wet) = blend(q[6]);
        let s = &mut self.s;
        for i in 0..BL {
            self.glide += (time - self.glide) * 0.0003;
            self.ph += inc;
            self.ph -= self.ph.floor();
            let mo = q[5] * q[5] * 160.0 * (1.0 + fsin(self.ph));
            let (a, b) = (self.m.left(self.glide + mo), self.m.right(self.glide + mo));
            s[0] += (a - s[0]) * hi;
            s[1] += (b - s[1]) * hi;
            s[2] += (s[0] - s[2]) * lo;
            s[3] += (s[1] - s[3]) * lo;
            let (x, y) = (ftanh(s[0] - s[2]), ftanh(s[1] - s[3]));
            if pp {
                self.m.put((l[i] + r[i]) * 0.6 + y * fb, x * fb);
            } else {
                self.m.put(l[i] + x * fb, r[i] + y * fb);
            }
            l[i] = l[i] * dry + x * wet;
            r[i] = r[i] * dry + y * wet;
        }
    }
    fn echo(&mut self, q: &[f32], t: &[f32], sec: f32, l: &mut Buf, r: &mut Buf) {
        let time = fit(div_beats(t[0]) * sec * SRF);
        let dr = 1.0 + q[3] * q[3] * 6.0;
        let hi = coef(900.0 * 12f32.powf(q[4]));
        let lo = FIXED.echo_low;
        if self.glide == 0.0 {
            self.glide = time;
        }
        let (dry, wet) = blend(q[6]);
        let s = &mut self.s;
        for i in 0..BL {
            // the motor takes time to change speed, which bends the pitch
            self.glide += (time - self.glide) * 0.00006;
            self.ph += 0.7 / SRF;
            self.ph -= self.ph.floor();
            self.ph2 += 6.1 / SRF;
            self.ph2 -= self.ph2.floor();
            let w = q[2] * q[2] * (260.0 * (1.0 + fsin(self.ph)) + 18.0 * (1.0 + fsin(self.ph2)));
            let g = self.glide;
            let (a, b) = (self.m.left(g + w), self.m.right(g + w + q[5] * 900.0));
            let h3 = self.m.left((g + w) * 0.5) * q[5] * 0.5;
            s[0] += (a + h3 - s[0]) * hi;
            s[1] += (b + h3 - s[1]) * hi;
            s[2] += (s[0] - s[2]) * lo;
            s[3] += (s[1] - s[3]) * lo;
            let (x, y) = (s[0] - s[2], s[1] - s[3]);
            self.m.put(ftanh((l[i] + x * q[1] * 1.15) * dr) / dr.sqrt(), ftanh((r[i] + y * q[1] * 1.15) * dr) / dr.sqrt());
            l[i] = l[i] * dry + x * wet;
            r[i] = r[i] * dry + y * wet;
        }
    }
    fn reverb(&mut self, q: &[f32], l: &mut Buf, r: &mut Buf) {
        // eight delay lines feeding each other through a lossless matrix; the pre-delay lives in the right memory
        const D: [f32; 8] = [1433.0, 1801.0, 2137.0, 2503.0, 2909.0, 3301.0, 3733.0, 4231.0];
        const A: [u32; 4] = [211, 347, 557, 773];
        const S: usize = 8192;
        const K: u32 = S as u32 - 1;
        let sz = 0.35 + q[0] * 1.35;
        let rt = 0.25 * 60f32.powf(q[1]);
        let dm = coef(900.0 * 18f32.powf(1.0 - q[2]));
        let lo = coef(20.0 * 40f32.powf(q[4]));
        let len: [f32; 8] = D.map(|d| d * sz);
        let g: [f32; 8] = len.map(|n| 0.001f32.powf(n / (SRF * rt)));
        let pre = 1 + (q[3] * q[3] * SRF * 0.25) as u32;
        let wd = q[5];
        let (dry, wet) = blend(q[6]);
        let (ln, pr) = (&mut self.m.l[..], &mut self.m.r[..]);
        for i in 0..BL {
            self.rw = self.rw.wrapping_add(1);
            let rw = self.rw;
            pr[(rw & 16383) as usize] = (l[i] + r[i]) * 0.5;
            let mut x = pr[(rw.wrapping_sub(pre) & 16383) as usize];
            self.s[0] += (x - self.s[0]) * lo;
            x -= self.s[0];
            for (a, back) in A.iter().enumerate() {
                let o = 16384 + a * 1024;
                let z = pr[o + (rw.wrapping_sub(*back) & 1023) as usize];
                let y = x - z * 0.62;
                pr[o + (rw & 1023) as usize] = y;
                x = z + y * 0.62;
            }
            self.ph += 0.31 / SRF;
            self.ph -= self.ph.floor();
            let mut v = [0.0f32; 8];
            let mut sum = 0.0;
            for j in 0..8 {
                let b = len[j] + if j < 4 { 7.0 * fsin(self.ph + j as f32 * 0.25) + 8.0 } else { 0.0 };
                let f = b.floor();
                let u = b - f;
                let k = rw.wrapping_sub(f as u32);
                let (c, d) = (ln[j * S + (k & K) as usize], ln[j * S + (k.wrapping_sub(1) & K) as usize]);
                let y = c + (d - c) * u;
                self.damp[j] += (y - self.damp[j]) * dm;
                v[j] = self.damp[j] * g[j];
                sum += v[j];
            }
            sum *= 0.25;
            for j in 0..8 {
                ln[j * S + (rw & K) as usize] = v[(j + 1) & 7] - sum + x * if j & 1 == 1 { 0.5 } else { -0.5 };
            }
            let a = (v[0] - v[2] + v[4] - v[6]) * 0.9;
            let b = (v[1] - v[3] + v[5] - v[7]) * 0.9;
            let c = (a + b) * 0.5;
            let a = c + (a - c) * wd * 1.3;
            let b = c + (b - c) * wd * 1.3;
            l[i] = l[i] * dry + a * wet;
            r[i] = r[i] * dry + b * wet;
        }
    }
    fn filter(&mut self, q: &[f32], t: &[f32], c: &Clock, l: &mut Buf, r: &mut Buf) {
        let pk = peak(l, r);
        self.s[0] += (pk - self.s[0]) * if pk > self.s[0] { 0.3 } else { 0.01 };
        let mut b = c.beat / div_beats(t[4]) as f64;
        if !c.play {
            self.ph = frac(self.ph + BLF * c.bpm / (60.0 * SRF) / div_beats(t[4]));
            b = self.ph as f64;
        }
        let cut = q[1] + fsin((b - b.floor()) as f32) * q[5] * 0.5 + self.s[0] * q[6];
        let (mut a, mut d) = (*l, *r);
        self.filt.run(iround(t[0]), cut_hz(cut), q[2], q[3], &mut a, &mut d);
        for i in 0..BL {
            l[i] += (a[i] - l[i]) * q[7];
            r[i] += (d[i] - r[i]) * q[7];
        }
        self.meter = clampf(cut, 0.0, 1.0);
    }
}

pub fn peak(l: &Buf, r: &Buf) -> f32 {
    l.iter().chain(r).fold(0.0, |m, x| maxf(m, x.abs()))
}
