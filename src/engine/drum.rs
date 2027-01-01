//! Sixteen drum pads. Each one is a synthesised drum or a sample.
use super::dsp::*;
use super::filter::{Filter, HP12, LP12, Svf};
use std::sync::Arc;

/// A recording. `rate` is the file rate divided by the engine rate.
pub struct Sample {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub rate: f32,
}

#[derive(Clone)]
struct V {
    on: bool,
    vel: f32,
    rest_l: f32,
    rest_r: f32,
    last_l: f32,
    last_r: f32,
    pos: f64,
    t: i32,
    ph: [f32; 6],
    e1: f32,
    e2: f32,
    e3: f32,
    f1: Svf,
    f2: Svf,
    out: Filter,
    r: Rng,
    s: Option<Arc<Sample>>,
}
impl Default for V {
    fn default() -> Self {
        V {
            on: false,
            vel: 0.0,
            rest_l: 0.0,
            rest_r: 0.0,
            last_l: 0.0,
            last_r: 0.0,
            pos: 0.0,
            t: 0,
            ph: [0.0; 6],
            e1: 1.0,
            e2: 1.0,
            e3: 1.0,
            f1: Svf::default(),
            f2: Svf::default(),
            out: Filter::default(),
            r: Rng::default(),
            s: None,
        }
    }
}

/// The factor that lets a level fall to 1/e in this time.
fn fall(sec: f32) -> f32 {
    (-1.0 / (SRF * maxf(sec, 0.0002))).exp()
}
#[inline(always)]
fn env(e: &mut f32, c: f32) -> f32 {
    let x = *e;
    *e *= c;
    x
}
#[inline(always)]
fn osc(ph: &mut f32, hz: f32) -> f32 {
    *ph += hz / SRF;
    *ph -= ph.floor();
    fsin(*ph)
}
fn tan_hz(hz: f32, lo: f32, hi: f32) -> f32 {
    (PI * clampf(hz, lo, hi) / SRF).tan()
}
/// Six clashing square waves, the source of analog cymbals.
#[inline(always)]
fn metal(o: &mut V, k: f32) -> f32 {
    const H: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
    let mut y = 0.0;
    for (ph, h) in o.ph.iter_mut().zip(H) {
        *ph += h * k / SRF;
        *ph -= ph.floor();
        y += if *ph < 0.5 { 1.0 } else { -1.0 };
    }
    y * 0.1667
}
/// Stops a sound at once; what is left of its level fades within a few milliseconds.
fn cut(o: &mut V) {
    o.on = false;
    o.rest_l += o.last_l;
    o.rest_r += o.last_r;
    o.last_l = 0.0;
    o.last_r = 0.0;
}

pub struct Drums {
    v: [V; PADS],
    pub flash: [f32; PADS],
    pub smp: [Option<Arc<Sample>>; PADS],
    rc: f32,
}
impl Default for Drums {
    fn default() -> Self {
        Drums { v: std::array::from_fn(|i| V { r: Rng(1000 + i as u32 * 7919), ..V::default() }), flash: [0.0; PADS], smp: Default::default(), rc: fall(0.0015) }
    }
}

const fn at(pad: usize, i: usize) -> usize {
    p::drum(pad, i)
}

impl Drums {
    pub fn idle(&self) -> bool {
        self.v.iter().all(|o| !o.on && o.rest_l.abs() + o.rest_r.abs() <= 1e-5)
    }
    pub fn hit(&mut self, pad: usize, vel: f32, t: &[f32; NP]) {
        if pad >= PADS {
            return;
        }
        let ck = iround(t[at(pad, p::D_CHOKE)]);
        for i in 0..PADS {
            if i != pad && ck != 0 && self.v[i].on && iround(t[at(i, p::D_CHOKE)]) == ck {
                cut(&mut self.v[i]);
            }
        }
        let o = &mut self.v[pad];
        if o.on {
            cut(o);
        }
        *o = V { r: o.r.clone(), rest_l: o.rest_l, rest_r: o.rest_r, on: true, vel, s: self.smp[pad].clone(), ..V::default() };
        self.flash[pad] = vel;
    }
    pub fn all_off(&mut self) {
        for o in &mut self.v {
            if o.on {
                cut(o);
            }
        }
    }
    pub fn render(&mut self, p: &[f32; NP], t: &[f32; NP], l: &mut Buf, r: &mut Buf) {
        for i in 0..PADS {
            self.flash[i] *= 0.992;
            let o = &mut self.v[i];
            if o.on {
                one(o, iround(t[at(i, 0)]), &p[at(i, 0)..at(i, 0) + p::D_SIZE], l, r);
            }
            if o.rest_l.abs() + o.rest_r.abs() > 1e-5 {
                for k in 0..BL {
                    l[k] += o.rest_l;
                    r[k] += o.rest_r;
                    o.rest_l *= self.rc;
                    o.rest_r *= self.rc;
                }
            }
        }
    }
}

fn one(o: &mut V, m: i32, q: &[f32], l: &mut Buf, r: &mut Buf) {
    let (mut a, mut b): (Buf, Buf) = ([0.0; BL], [0.0; BL]);
    let (tn, dc, tone, sn) = (q[p::D_TUNE], q[p::D_DECAY], q[p::D_TONE], q[p::D_SNAP]);
    let k = 2f32.powf(tn);
    let (mut stereo, mut end) = (false, false);
    match m {
        // kicks: 808, 909, hard
        0..=2 => {
            let j = m as usize;
            let base = [46.0, 52.0, 50.0][j] * k;
            let sw = [3.0, 5.5, 8.0][j] * (0.3 + tone * 1.4);
            let c1 = fall((if j > 0 { 0.09 } else { 0.18 }) + dc * dc * if j > 0 { 0.5 } else { 1.6 });
            let c2 = fall([0.012, 0.022, 0.03][j] * (0.6 + tone));
            let c3 = fall(0.0015 + sn * 0.004);
            for a in &mut a {
                let (e, s, c) = (env(&mut o.e1, c1), env(&mut o.e2, c2), env(&mut o.e3, c3));
                let mut y = osc(&mut o.ph[0], base * (1.0 + sw * s));
                if j == 2 {
                    y = ftanh(y * 3.5) * 0.9;
                }
                *a = y * e * 1.1 + c * sn * (o.r.bi() * 0.6 + if j > 0 { 0.5 } else { 0.2 });
            }
            end = o.e1 < 1e-4;
        }
        // snares: 808, 909
        3 | 4 => {
            let n9 = m == 4;
            let f1 = (if n9 { 185.0 } else { 172.0 }) * k;
            let c1 = fall(0.03 + dc * 0.12);
            let c2 = fall(0.04 + dc * dc * 0.5);
            let c3 = fall(0.006);
            let g = tan_hz((1200.0 + tone * 6000.0) * if n9 { 1.3 } else { 1.0 }, 100.0, 15000.0);
            let gh = (PI * (if n9 { 900.0 } else { 1400.0 }) / SRF).tan();
            for a in &mut a {
                let (e, n, s) = (env(&mut o.e1, c1), env(&mut o.e2, c2), env(&mut o.e3, c3));
                let y = osc(&mut o.ph[0], f1 * (1.0 + (if n9 { 1.2 } else { 0.5 }) * s)) * 0.6 + osc(&mut o.ph[1], f1 * 1.83 * (1.0 + s * 0.5)) * 0.35;
                let (lp, bp, _) = o.f1.run(o.r.bi(), g, 1.1);
                let (_, _, hp) = o.f2.run(lp + bp * 0.5, gh, 1.2);
                *a = y * e * (1.15 - sn * 0.5) + hp * n * (0.3 + sn * 1.1);
            }
            end = o.e1 < 1e-4 && o.e2 < 1e-4;
        }
        // clap
        5 => {
            let c = fall(0.05 + dc * dc * 0.5);
            let cb = fall(0.006);
            let g = tan_hz((700.0 + tone * 1600.0) * k, 100.0, 9000.0);
            let gap = (SRF * (0.007 + sn * 0.009)) as i32;
            for a in &mut a {
                if o.t != 0 && o.t % gap == 0 && o.t < gap * 4 {
                    o.e2 = 1.0;
                }
                let e = if o.t < gap * 3 { env(&mut o.e2, cb) } else { env(&mut o.e1, c) };
                let (_, bp, _) = o.f1.run(o.r.bi(), g, 0.55);
                *a = bp * e * 1.5;
                o.t += 1;
            }
            end = o.e1 < 1e-4;
        }
        // hats, crash, ride
        6 | 7 | 13 | 14 => {
            let (crash, ride) = (m == 13, m == 14);
            let len = match m {
                6 => 0.012 + dc * dc * 0.12,
                7 => 0.08 + dc * dc * 0.7,
                13 => 0.35 + dc * dc * 2.0,
                _ => 0.3 + dc * dc * 1.8,
            };
            let c = fall(len);
            let c2 = fall(len * 0.12);
            let nz = if crash {
                0.8
            } else if ride {
                0.15
            } else {
                0.35 + sn * 0.4
            };
            let g = tan_hz((3500.0 + tone * 7500.0) * if ride { 0.7 } else { 1.0 }, 100.0, 18000.0);
            let g2 = tan_hz(6000.0 + tone * 9000.0, 100.0, 19000.0);
            for a in &mut a {
                let (e, s) = (env(&mut o.e1, c), env(&mut o.e2, c2));
                let y = metal(o, k * if ride { 1.5 } else { 1.0 }) * (1.2 - nz * 0.6) + o.r.bi() * nz * 0.6;
                let (_, _, h) = o.f1.run(y, g, 0.9);
                let (_, bp, _) = o.f2.run(h, g2, 0.8);
                let ping = if ride { osc(&mut o.ph[5], 2900.0 * k) * 0.12 * (0.3 + s) } else { 0.0 };
                *a = ((h * 0.7 + bp * 0.6) * (e + s * sn * 0.8) + ping * e) * 1.1;
            }
            end = o.e1 < 1e-4;
        }
        // rim
        8 => {
            let c = fall(0.006 + dc * 0.03);
            let c2 = fall(0.0015);
            for a in &mut a {
                let e = env(&mut o.e1, c);
                *a = (osc(&mut o.ph[0], 1680.0 * k) * (0.3 + tone * 0.6) + osc(&mut o.ph[1], 480.0 * k) * 0.7) * e + o.r.bi() * env(&mut o.e2, c2) * sn;
            }
            end = o.e1 < 1e-4;
        }
        // tom, conga
        9 | 10 => {
            let co = m == 10;
            let f = (if co { 210.0 } else { 110.0 }) * k;
            let c = fall(0.06 + dc * dc * if co { 0.35 } else { 0.9 });
            let c2 = fall(0.03);
            let c3 = fall(0.004);
            for a in &mut a {
                let (e, s, n) = (env(&mut o.e1, c), env(&mut o.e2, c2), env(&mut o.e3, c3));
                *a = (osc(&mut o.ph[0], f * (1.0 + s * (if co { 0.15 } else { 0.7 }) * (0.3 + tone))) + 0.2 * osc(&mut o.ph[1], f * 1.59) * s) * e + o.r.bi() * n * sn * 0.6;
            }
            end = o.e1 < 1e-4;
        }
        // cowbell
        11 => {
            let c = fall(0.05 + dc * dc * 0.5);
            let c2 = fall(0.012);
            let g = tan_hz((1200.0 + tone * 3000.0) * k, 100.0, 15000.0);
            for a in &mut a {
                o.ph[0] = frac(o.ph[0] + 540.0 * k / SRF);
                o.ph[1] = frac(o.ph[1] + 800.0 * k / SRF);
                let y = (if o.ph[0] < 0.5 { 0.5 } else { -0.5 }) + (if o.ph[1] < 0.5 { 0.5 } else { -0.5 });
                let (_, bp, _) = o.f1.run(y, g, 0.6);
                *a = bp * (env(&mut o.e1, c) * 0.6 + env(&mut o.e2, c2) * (0.3 + sn));
            }
            end = o.e1 < 1e-4;
        }
        // clave
        12 => {
            let c = fall(0.012 + dc * 0.08);
            for a in &mut a {
                *a = (osc(&mut o.ph[0], (2000.0 + tone * 1000.0) * k) + sn * 0.3 * osc(&mut o.ph[1], 5200.0 * k)) * env(&mut o.e1, c) * 0.8;
            }
            end = o.e1 < 1e-4;
        }
        // shaker
        15 => {
            let c = fall(0.02 + dc * dc * 0.25);
            let at = SRF * (0.002 + (1.0 - sn) * 0.03);
            let g = tan_hz((4000.0 + tone * 8000.0) * k, 100.0, 18000.0);
            for a in &mut a {
                let e = if (o.t as f32) < at { o.t as f32 / at } else { env(&mut o.e1, c) };
                let (_, bp, _) = o.f1.run(o.r.bi(), g, 0.7);
                *a = bp * e * 0.9;
                o.t += 1;
            }
            end = o.e1 < 1e-4;
        }
        // zap
        16 => {
            let c = fall(0.04 + dc * dc * 0.6);
            let c2 = fall(0.008 + tone * 0.12);
            for a in &mut a {
                let s = env(&mut o.e2, c2);
                let y = osc(&mut o.ph[0], 70.0 * k * (1.0 + (20.0 + sn * 60.0) * s * s));
                *a = (y + 0.3 * ftanh(y * 4.0)) * env(&mut o.e1, c) * 0.8;
            }
            end = o.e1 < 1e-4;
        }
        // sample: tone = start point, snap = attack softness, full decay = play to the end
        _ => {
            let Some(s) = o.s.as_ref().filter(|s| !s.l.is_empty() && s.rate > 0.0 && s.rate <= 16.0) else {
                o.on = false;
                return;
            };
            stereo = true;
            let n = s.l.len() as f64 - 1.0;
            if o.t == 0 {
                o.pos = tone as f64 * 0.95 * n;
                o.t = 1;
                o.e2 = 0.0;
            }
            let st = (s.rate * 2f32.powf(tn * 2.0)) as f64;
            let c = if dc > 0.99 { 1.0 } else { fall(0.01 + dc * dc * 3.0) };
            let at = 1.0 / (SRF * (0.0005 + sn * sn * 0.4));
            for i in 0..BL {
                if o.pos >= n {
                    end = true;
                    continue;
                }
                let j = o.pos as usize;
                let x = (o.pos - j as f64) as f32;
                o.e2 = minf(1.0, o.e2 + at);
                let e = env(&mut o.e1, c) * o.e2;
                a[i] = (s.l[j] + (s.l[j + 1] - s.l[j]) * x) * e;
                b[i] = (s.r[j] + (s.r[j + 1] - s.r[j]) * x) * e;
                o.pos += st;
            }
            if o.e1 < 1e-4 {
                end = true;
            }
        }
    }
    if !stereo {
        b = a;
    }
    let d = q[p::D_DRIVE];
    if d > 0.005 {
        let pre = 1.0 + d * d * 14.0;
        let post = 1.0 / pre.powf(0.4);
        for i in 0..BL {
            a[i] = ftanh(a[i] * pre) * post;
            b[i] = ftanh(b[i] * pre) * post;
        }
    }
    let f = q[p::D_FILTER];
    if f < -0.01 {
        o.out.run(LP12, cut_hz(1.0 + f * 0.8), 0.25, 0.0, &mut a, &mut b);
    } else if f > 0.01 {
        o.out.run(HP12, cut_hz(f * 0.8), 0.25, 0.0, &mut a, &mut b);
    }
    let g = o.vel * q[p::D_LEVEL] * q[p::D_LEVEL] * 1.25;
    let pn = q[p::D_PAN];
    let (gl, gr) = (g * minf(1.0, 1.0 - pn), g * minf(1.0, 1.0 + pn));
    for i in 0..BL {
        a[i] *= gl;
        b[i] *= gr;
        l[i] += a[i];
        r[i] += b[i];
    }
    o.last_l = a[BL - 1];
    o.last_r = b[BL - 1];
    if end {
        cut(o);
    }
}
