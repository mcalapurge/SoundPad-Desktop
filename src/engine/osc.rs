//! Oscillators: band-limited classic waves, a 7-voice super saw, and wavetables.
use super::dsp::*;
use std::sync::LazyLock;

pub const TABLES: usize = 16;
pub const FRAMES: usize = 16;
pub const LEN: usize = 2048;
const BANDS: usize = 10;

/// 16 tables x 16 frames x 10 octave bands of 2048 samples, computed once at start-up.
pub struct Wavetables(Vec<f32>);
static TABLE: LazyLock<Wavetables> = LazyLock::new(Wavetables::new);

type C = (f32, f32);
fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn fft(a: &mut [C], inverse: bool) {
    let n = a.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            a.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let w: Vec<C> = (0..len / 2)
            .map(|i| {
                let t = 2.0 * PI * i as f32 / len as f32 * if inverse { 1.0 } else { -1.0 };
                (t.cos(), t.sin())
            })
            .collect();
        for i in (0..n).step_by(len) {
            for j in 0..len / 2 {
                let u = a[i + j];
                let v = mul(a[i + j + len / 2], w[j]);
                a[i + j] = (u.0 + v.0, u.1 + v.1);
                a[i + j + len / 2] = (u.0 - v.0, u.1 - v.1);
            }
        }
        len <<= 1;
    }
}
fn s(x: f32) -> f32 {
    (2.0 * PI * x).sin()
}
fn saw_up(x: f32) -> f32 {
    2.0 * frac(x) - 1.0
}
/// Sum of harmonics with an amplitude rule.
fn add(x: f32, n: i32, amp: impl Fn(f32) -> f32) -> f32 {
    let mut y = 0.0;
    for h in 1..=n {
        y += s(x * h as f32) * amp(h as f32);
    }
    y
}
fn formant(h: f32, c: f32, w: f32) -> f32 {
    let d = (h - c) / w;
    (-d * d).exp()
}
fn shape(t: usize, m: f32, x: f32) -> f32 {
    match t {
        0 => {
            let a = [s(x), 1.0 - 4.0 * (frac(x + 0.25) - 0.5).abs(), -saw_up(x), if x < 0.5 { 1.0 } else { -1.0 }];
            let p = m * 2.999;
            let i = p as usize;
            a[i] + (a[i + 1] - a[i]) * (p - i as f32)
        }
        1 => {
            if x < 0.5 - m * 0.46 {
                1.0
            } else {
                -1.0
            }
        }
        2 => add(x, 2 + (m * 46.0) as i32, |h| 1.0 / h),
        3 => {
            // vowels A E I O U for a voice near 130 Hz
            const F: [[f32; 3]; 5] = [[5.6, 8.4, 18.8], [4.0, 15.0, 19.0], [2.1, 17.6, 23.0], [3.5, 6.2, 18.5], [2.5, 4.6, 17.3]];
            let p = m * 3.999;
            let i = p as usize;
            let q = p - i as f32;
            let c: [f32; 3] = std::array::from_fn(|k| F[i][k] + (F[i + 1][k] - F[i][k]) * q);
            add(x, 40, |h| 0.12 / h + formant(h, c[0], 1.6) + 0.6 * formant(h, c[1], 2.0) + 0.3 * formant(h, c[2], 2.5))
        }
        4 => s(x + (0.1 + m * 0.9) * s(x * 7.0) * 0.35) + 0.4 * s(x * 3.0 + m * 0.5 * s(x * 11.0)),
        5 => s(x + m * 1.1 * s(x)),
        6 => s(x + m * 0.8 * s(x * 2.0) + m * 0.25 * s(x * 5.0)),
        7 => {
            let r = 1.0 + m * 7.0;
            saw_up(x * r) * (1.0 - x * 0.6)
        }
        8 => {
            const D: [f32; 9] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0];
            let mut y = 0.0;
            for (k, d) in D.iter().enumerate() {
                y += s(x * d) * clampf(m * 9.0 - k as f32 + 1.0, 0.0, 1.0) * if k > 0 { 0.7 } else { 1.0 };
            }
            y
        }
        9 => s(x) + m * (0.5 * s(x * 13.0) + 0.4 * s(x * 19.0 + 0.2) + 0.3 * s(x * 31.0 + 0.6)) + 0.3 * s(x * 5.0) * (1.0 - m),
        10 => {
            let n = 2f32.powf(1.0 + (1.0 - m) * 5.0);
            (s(x) * n + 0.5).floor() / n
        }
        11 => (s(x + 0.45 * m * s(x * 3.0)) * (1.0 + 5.0 * m)).tanh() + 0.4 * m * s(x * (2 + iround(m * 5.0)) as f32 + 0.3 * s(x * 2.0)),
        12 => add(x, 36, |h| (formant(h, 4.0 + m * 3.0, 2.0) + 0.5 * formant(h, 12.0 + m * 10.0, 4.0)) * (0.6 + 0.4 * s(h * 0.37)) + if h == 1.0 { 0.8 } else { 0.0 }),
        13 => s(x) * s(x * (2 + iround(m * 3.0)) as f32) + 0.6 * s(x * 9.0 + m * s(x * 4.0)) * m,
        14 => s((1.0 + m * 5.0) * 0.25 * s(x) + 0.02),
        _ => {
            // drifting random spectrum
            let mut y = 0.0;
            for h in 1..48 {
                let h = h as f32;
                let r = frac((h * 12.9898).sin() * 43758.5);
                let q = frac((h * 78.233).sin() * 12543.1);
                y += s(x * h + r) * (0.3 + 0.7 * s(q + m * (1 + iround(q * 2.0)) as f32).abs()) / h.powf(0.8);
            }
            y
        }
    }
}

impl Wavetables {
    pub fn get() -> &'static Wavetables {
        &TABLE
    }
    fn at(t: usize, f: usize, b: usize) -> usize {
        ((t * FRAMES + f) * BANDS + b) * (LEN + 1)
    }
    /// The full-bandwidth picture of a table at a position 0..1, for the screen.
    pub fn picture(table: usize, at: f32, out: &mut [f32]) {
        let w = &Self::get().0;
        let p = clampf(at, 0.0, 1.0) * (FRAMES as f32 - 1.001);
        let i = p as usize;
        let q = p - i as f32;
        let (a, b) = (Self::at(table.min(TABLES - 1), i, 1), Self::at(table.min(TABLES - 1), i + 1, 1));
        let n = out.len();
        for (k, o) in out.iter_mut().enumerate() {
            let x = k * LEN / n;
            *o = w[a + x] + (w[b + x] - w[a + x]) * q;
        }
    }
    /// The band whose top harmonic stays below the Nyquist limit for this phase step.
    fn band(inc: f32) -> usize {
        let mut b = 0;
        let mut h = inc * 1024.0;
        while h > 0.5 && b < BANDS - 1 {
            h *= 0.5;
            b += 1;
        }
        b
    }
    fn new() -> Self {
        let mut data = vec![0.0f32; TABLES * FRAMES * BANDS * (LEN + 1)];
        let mut f: Vec<C> = vec![(0.0, 0.0); LEN];
        let mut g = f.clone();
        for t in 0..TABLES {
            for fr in 0..FRAMES {
                for (i, x) in f.iter_mut().enumerate() {
                    *x = (shape(t, fr as f32 / (FRAMES as f32 - 1.0), (i as f32 + 0.5) / LEN as f32), 0.0);
                }
                fft(&mut f, false);
                f[0] = (0.0, 0.0);
                let mut gain = 0.0;
                for b in 0..BANDS {
                    let top = (LEN / 2) >> b;
                    g.fill((0.0, 0.0));
                    for h in 1..top + (b == BANDS - 1) as usize {
                        let w = if h as f32 > top as f32 * 0.75 { (top as i32 - h as i32 + 1) as f32 / (top as f32 * 0.25 + 1.0) } else { 1.0 };
                        g[h] = (f[h].0 * w, f[h].1 * w);
                        g[LEN - h] = (f[LEN - h].0 * w, f[LEN - h].1 * w);
                    }
                    fft(&mut g, true);
                    // equal loudness between frames, with a limit on peaks
                    if b == 0 {
                        let (mut e, mut pk) = (0.0f32, 0.0f32);
                        for c in &g {
                            e += c.0 * c.0;
                            pk = maxf(pk, c.0.abs());
                        }
                        gain = minf(0.6 / (e / LEN as f32 + 1e-9).sqrt(), 1.3 / (pk + 1e-9));
                    }
                    let o = Self::at(t, fr, b);
                    for i in 0..LEN {
                        data[o + i] = g[i].0 * gain;
                    }
                    data[o + LEN] = data[o];
                }
            }
        }
        Wavetables(data)
    }
}

pub const SAW: i32 = 0;
pub const SQUARE: i32 = 1;
pub const TRI: i32 = 2;
pub const SINE: i32 = 3;
pub const SUPER: i32 = 4;

const N: usize = 8;
const OFS: [f32; 7] = [0.0, -0.11002313, 0.10745242, -0.06288439, 0.06216538, -0.01952356, 0.01991221];
const PANS: [f32; 7] = [0.0, -0.9, 0.9, 0.6, -0.6, -0.3, 0.3];

/// One oscillator of a voice, with up to seven detuned copies spread over the stereo field.
#[derive(Clone, Default)]
pub struct Osc {
    ph: [f32; N],
    pos: f32,
}
/// What the player set, for one block.
pub struct Wave {
    pub kind: i32,
    pub table: i32,
    pub shape: f32,
    pub spread: f32,
    pub width: f32,
    pub hz: f32,
}
#[derive(Default)]
struct Lanes {
    n: usize,
    inc: [f32; N],
    inv: [f32; N],
    gl: [f32; N],
    gr: [f32; N],
}

#[inline(always)]
fn saw(t: f32, inc_inv: f32) -> f32 {
    let u = maxf(0.0, 1.0 - t * inc_inv);
    let v = maxf(0.0, 1.0 - (1.0 - t) * inc_inv);
    2.0 * t - 1.0 + u * u - v * v
}

impl Osc {
    /// Starts every copy at a random place.
    pub fn start(&mut self, r: &mut Rng) {
        for p in &mut self.ph {
            *p = r.uni();
        }
    }
    #[inline(always)]
    fn lanes(&mut self, a: &Lanes, pm: Option<&Buf>, l: &mut Buf, r: &mut Buf, f: impl Fn(f32, f32, usize) -> f32) {
        for i in 0..a.n {
            let (mut t, inc, q, x, y) = (self.ph[i], a.inc[i], a.inv[i], a.gl[i], a.gr[i]);
            for k in 0..BL {
                t += inc;
                t -= if t >= 1.0 { 1.0 } else { 0.0 };
                let s = f(if let Some(pm) = pm { frac(t + pm[k]) } else { t }, q, k);
                l[k] += s * x;
                r[k] += s * y;
            }
            self.ph[i] = t;
        }
    }
    /// Writes one block. `pm` shifts the phase (in cycles) of every wave except the super saw.
    pub fn render(&mut self, w: &Wave, pm: Option<&Buf>, l: &mut Buf, r: &mut Buf) {
        let mut a = Lanes { n: 1, ..Default::default() };
        let base = clampf(w.hz / SRF, 0.0, 0.45);
        if w.kind == SUPER {
            // detune and mix curves measured from a JP-8000 (A. Szabo, 2010)
            let x = clampf(w.shape, 0.0, 1.0) as f64;
            const K: [f64; 12] = [
                0.0030115596,
                0.6717417634,
                -24.1878824391,
                404.2703938388,
                -3425.0836591318,
                17019.9518580080,
                -53046.9642751875,
                106649.6679158292,
                -138150.6761080548,
                111363.4808729368,
                -50818.8652045924,
                10028.7312891634,
            ];
            let mut d = 0.0f64;
            for k in K.iter().rev() {
                d = d * x + k;
            }
            let m = w.spread;
            let c = -0.55366 * m + 0.99785;
            let sd = maxf(0.0, -0.73764 * m * m + 1.2841 * m + 0.044372);
            for i in 0..7 {
                a.inc[i] = minf(0.45, base * (1.0 + OFS[i] * d as f32));
                let g = (if i > 0 { sd } else { c }) * 0.55;
                let p = PANS[i] * w.width;
                a.gl[i] = g * (1.0 - p).sqrt();
                a.gr[i] = g * (1.0 + p).sqrt();
            }
        } else if w.spread > 0.01 {
            a.n = 5;
            for i in 0..5 {
                a.inc[i] = minf(0.45, base * (1.0 + OFS[i] * w.spread * w.spread * 0.6));
                let p = PANS[i] * w.width;
                a.gl[i] = 0.5 * (1.0 - p).sqrt();
                a.gr[i] = 0.5 * (1.0 + p).sqrt();
            }
        } else {
            a.inc[0] = base;
            a.gl[0] = 1.0;
            a.gr[0] = 1.0;
        }
        for i in 0..N {
            a.inv[i] = if a.inc[i] > 1e-7 { 1.0 / a.inc[i] } else { 0.0 };
        }
        if w.kind == SUPER {
            for k in 0..BL {
                let (mut x, mut y) = (0.0, 0.0);
                let mut o = [0.0f32; N];
                for i in 0..N {
                    let mut t = self.ph[i] + a.inc[i];
                    t -= if t >= 1.0 { 1.0 } else { 0.0 };
                    self.ph[i] = t;
                    o[i] = saw(t, a.inv[i]);
                }
                for i in 0..N {
                    x += o[i] * a.gl[i];
                    y += o[i] * a.gr[i];
                }
                l[k] = x;
                r[k] = y;
            }
            return;
        }
        l.fill(0.0);
        r.fill(0.0);
        match w.kind {
            SAW => self.lanes(&a, pm, l, r, |t, q, _| saw(t, q) * 0.8),
            SQUARE => {
                let w = 0.5 - clampf(w.shape, 0.0, 1.0) * 0.46;
                self.lanes(&a, pm, l, r, |t, q, _| {
                    let mut u = t + w;
                    u -= if u >= 1.0 { 1.0 } else { 0.0 };
                    (saw(t, q) - saw(u, q)) * 0.7
                })
            }
            TRI => self.lanes(&a, pm, l, r, |t, _, _| 1.0 - 4.0 * (t - 0.5).abs()),
            SINE => {
                let w = w.shape * 0.6;
                self.lanes(&a, pm, l, r, |t, _, _| fsin(t + w * fsin(t)))
            }
            _ => {
                // the position glides over the block so sweeps stay smooth
                let tb = w.table.clamp(0, TABLES as i32 - 1) as usize;
                let p0 = self.pos;
                let dp = (clampf(w.shape, 0.0, 1.0) * (FRAMES as f32 - 1.001) - self.pos) / BLF;
                self.pos += dp * BLF;
                let data = &Wavetables::get().0[Wavetables::at(tb, 0, Wavetables::band(base))..];
                const ST: usize = BANDS * (LEN + 1);
                self.lanes(&a, pm, l, r, |t, _, k| {
                    let p = p0 + dp * (k + 1) as f32;
                    let f = (p as i32).clamp(0, FRAMES as i32 - 2) as usize;
                    let q = p - f as f32;
                    let x = t * LEN as f32;
                    let i = (x as usize).min(LEN - 1);
                    let x = x - i as f32;
                    let a = f * ST + i;
                    let c = a + ST;
                    let u = data[a] + (data[a + 1] - data[a]) * x;
                    let v = data[c] + (data[c + 1] - data[c]) * x;
                    u + (v - u) * q
                })
            }
        }
    }
}
