//! The instrument of a track: the synth in three parts, or the drum pads.
use super::{Out, pads};
use crate::engine::{Wavetables, p};
use crate::gfx::*;
use crate::params::{self, round};
use crate::ui::*;
use eframe::egui::Color32;

#[derive(Default)]
pub struct State {
    tab: usize,
    /// The pad that the controls were laid out for.
    pub seen: usize,
}
const TABS: [&str; 3] = ["Oscillators", "Filter + Envelopes", "LFO + Arp"];

fn row(o: &mut Out, t: usize, y: f32, x: f32, w: f32, h: f32, ids: &[usize]) {
    let c = w / ids.len() as f32;
    for (i, id) in ids.iter().enumerate() {
        o.add(param(t, *id, x + i as f32 * c, y, c, h));
    }
}
pub(super) fn build(a: &mut App, o: &mut Out) {
    a.pages.sound.seen = a.s.pad;
    let (t, drum, tab) = (a.s.track, a.s.t().drum(), a.pages.sound.tab);
    o.add(
        label(At::new("type", 8.0, 198.0, 150.0, 52.0), if drum { "Drums" } else { "Synth" }, move |a| {
            a.choose("This track plays", &["Synth", "Drums"], Some(drum as usize), move |a, i| {
                if i != drum as usize {
                    a.s.mark("");
                    a.s.t_mut().v[p::T_TYPE] = i as f32;
                    a.s.t_mut().preset.clear();
                    a.s.push_values(t);
                }
            });
        })
        .on(a.color(t), |_| true),
    );
    o.add(button(
        At::new("preset", 166.0, 198.0, 330.0, 52.0),
        |a| if a.s.t().preset.is_empty() { "Choose a sound...".into() } else { a.s.t().preset.clone() },
        move |a| if drum { pads::kits(a) } else { pads::sounds(a) },
    ));
    if drum {
        return drums(a, o);
    }
    for (i, n) in TABS.iter().enumerate() {
        o.add(
            label(At::new(format!("tab{i}"), 510.0 + i as f32 * 254.0, 198.0, 248.0, 52.0), n, move |a| {
                a.pages.sound.tab = i;
                a.relayout();
            })
            .on(ink::ORANGE, move |a| a.pages.sound.tab == i),
        );
    }
    match tab {
        0 => {
            for k in 0..2 {
                let (s, x) = ([p::A, p::B][k], 8.0 + k as f32 * 634.0);
                let wave = round(a.s.t().v[s]);
                o.add(param(t, s, x + 130.0, 262.0, 230.0, 84.0).named("Wave"));
                if wave == params::TABLE {
                    o.add(param(t, s + 1, x + 366.0, 262.0, 252.0, 84.0).named("Table"));
                }
                for i in 2..8 {
                    o.add(param(t, s + i, x + 4.0 + (i - 2) as f32 * 622.0 / 6.0, 486.0, 622.0 / 6.0, 138.0).named(params::osc_name(wave, i)));
                }
            }
            row(o, t, 706.0, 16.0, 1248.0, 150.0, &[p::SUB, p::NOISE, p::FM, p::RING, p::DRIFT, p::WIDTH, p::GLIDE, p::MODE, p::GAIN]);
        }
        1 => {
            o.add(param(t, p::F_TYPE, 130.0, 262.0, 250.0, 84.0).named("Model"));
            row(o, t, 452.0, 12.0, 1256.0, 138.0, &[p::CUT, p::RES, p::F_DRIVE, p::F_ENV, p::F_KEY, p::VEL_FIL, p::HP_CUT, p::HP_RES]);
            row(o, t, 764.0, 12.0, 620.0, 138.0, &[26, 27, 28, 29]);
            row(o, t, 764.0, 648.0, 620.0, 138.0, &[30, 31, 32, 33]);
        }
        _ => {
            for (k, l) in [p::L1, p::L2].into_iter().enumerate() {
                let x = 12.0 + k as f32 * 634.0;
                row(o, t, 304.0, x, 622.0, 92.0, &[l, l + 4, l + 2]);
                row(o, t, 404.0, x, 622.0, 138.0, &[l + 1, l + 3]);
            }
            row(o, t, 620.0, 12.0, 620.0, 138.0, &[p::ENV_POS, p::ENV_PITCH, p::VEL_AMP]);
            row(o, t, 604.0, 646.0, 622.0, 104.0, &[p::ARP_ON, p::ARP_MODE, p::ARP_RATE]);
            row(o, t, 716.0, 646.0, 622.0, 138.0, &[p::ARP_OCT, p::ARP_GATE]);
        }
    }
}

struct DrumPad {
    at: At,
    i: usize,
}
impl Ctl for DrumPad {
    fn at(&self) -> &At {
        &self.at
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let (sel, c) = (a.s.pad == self.i, a.color(a.s.track));
        g.box_r(x, y, w, h, mix(if sel { mix(ink::RAISED, c, 0.45) } else { ink::RAISED }, c, a.s.live.flash[self.i] * 0.7), 8.0);
        if sel {
            g.frame(x, y, w, h, c, 3.0, 8.0);
        }
        g.text((self.i + 1).to_string(), x + 12.0, y + 20.0, 18.0, ink::DIM);
        g.text(pad_name(a, self.i), self.at.cx(), self.at.cy(), 21.0, ink::TEXT).mid().bold().max(w - 12.0);
        self.at.ring(g, a, focus, 10.0);
    }
    fn down(&self, a: &mut App, _: f32, _: f32, id: u64) {
        a.s.pad_down(id, self.i, None);
        a.relayout();
    }
    fn up(&self, a: &mut App, _: f32, _: f32, id: u64, _: bool) {
        a.s.pad_up(id);
    }
    fn press(&self, a: &mut App) {
        a.s.pad = self.i;
        a.s.blip(&[self.i as i32], 0.7, 220);
        a.relayout();
    }
}
fn drums(a: &mut App, o: &mut Out) {
    for i in 0..16 {
        o.add(DrumPad { at: At::new(format!("dp{i}"), 12.0 + (i % 4) as f32 * 142.0, 270.0 + (3 - i / 4) as f32 * 158.0, 136.0, 150.0), i });
    }
    let (t, pad) = (a.s.track, a.s.pad);
    let q = move |i| p::drum(pad, i);
    o.add(param(t, q(0), 610.0, 320.0, 320.0, 96.0).named("Sound"));
    o.add(param(t, q(9), 940.0, 320.0, 150.0, 96.0).named("Choke group"));
    o.add(label(At::new("load", 1100.0, 356.0, 164.0, 52.0), "Sample...", pads::samples));
    row(o, t, 440.0, 604.0, 664.0, 150.0, &[q(1), q(2), q(3), q(4)]);
    row(o, t, 606.0, 604.0, 664.0, 150.0, &[q(5), q(8), q(7), q(6)]);
    o.add(label(At::new("hear", 616.0, 790.0, 200.0, 64.0), "Play", move |a| a.s.blip(&[pad as i32], a.s.velocity() as f32 / 127.0, 220)));
    o.add(label(At::new("steps", 826.0, 790.0, 200.0, 64.0), "Steps...", |a| a.goto("NOTES")));
    o.add(label(At::new("rst", 1036.0, 790.0, 228.0, 64.0), "Reset pad", move |a| {
        a.s.mark("");
        let d = params::defaults(0);
        a.s.t_mut().v[q(0)..q(10)].copy_from_slice(&d[q(0)..q(10)]);
        a.s.push_values(t);
    }));
}

pub fn back(a: &mut App, g: &Gfx) {
    let c = a.color(a.s.track);
    if a.s.t().drum() {
        if a.pages.sound.seen != a.s.pad {
            a.relayout();
        }
        return g.panel(602.0, 262.0, 670.0, 644.0, &format!("Pad {}", a.s.pad + 1), c);
    }
    let v = |i: usize| a.s.shown(a.s.track, i);
    match a.pages.sound.tab {
        0 => {
            for (k, s) in [p::A, p::B].into_iter().enumerate() {
                let x = 8.0 + k as f32 * 634.0;
                g.panel(x, 258.0, 630.0, 376.0, ["Osc A", "Osc B"][k], c);
                g.well(x + 12.0, 354.0, 606.0, 122.0);
                wave(g, round(v(s)), round(v(s + 1)) as usize, v(s + 2), v(s + 3), [x + 18.0, 360.0, 594.0, 110.0], if v(s + 7) > 0.01 { c } else { ink::FAINT });
            }
            g.panel(8.0, 642.0, 1264.0, 264.0, "Mix + Voice", c);
        }
        1 => {
            g.panel(8.0, 258.0, 1264.0, 342.0, "Filter", c);
            curve(g, [394.0, 266.0, 866.0, 176.0], round(v(p::F_TYPE)), v(p::CUT), v(p::RES), v(p::HP_CUT), v(p::HP_RES), c);
            for (k, i) in [26, 30].into_iter().enumerate() {
                let x = 8.0 + k as f32 * 636.0;
                g.panel(x, 608.0, 628.0, 300.0, ["Amp envelope", "Filter envelope"][k], c);
                envelope(g, [x + 12.0, 648.0, 604.0, 110.0], [v(i), v(i + 1), v(i + 2), v(i + 3)], c);
            }
        }
        _ => {
            g.panel(8.0, 258.0, 630.0, 296.0, "LFO 1", c);
            g.panel(642.0, 258.0, 630.0, 296.0, "LFO 2", c);
            g.panel(8.0, 562.0, 630.0, 346.0, "Modulation", c);
            g.panel(642.0, 562.0, 630.0, 346.0, "Arpeggiator", c);
            g.text("Env = filter envelope. Shape sweeps the wavetable or super saw.", 28.0, 800.0, 19.0, ink::DIM).max(590.0);
            g.text("Hold keys or let a clip hold them; the arpeggio follows the tempo.", 660.0, 880.0, 19.0, ink::DIM).max(590.0);
        }
    }
}
fn wave(g: &Gfx, kind: i32, table: usize, sh: f32, sp: f32, [x, y, w, h]: [f32; 4], c: Color32) {
    const N: usize = 128;
    let mut f = [0f32; N];
    let mid = y + h / 2.0;
    if kind == params::TABLE {
        for k in (1..=4).rev() {
            let k = k as f32;
            Wavetables::picture(table, (sh + k * 0.12).min(1.0), &mut f);
            let pts: Vec<_> = f.iter().enumerate().map(|(i, v)| (x + w * i as f32 / N as f32 + k * 3.0, mid - v * h * 0.36 - k * 4.0)).collect();
            g.path(&pts, fade(c, 0.32 - k * 0.06), 2.0);
        }
        Wavetables::picture(table, sh, &mut f);
    } else {
        for (i, o) in f.iter_mut().enumerate() {
            let p = (i as f32 * 2.0 / N as f32) % 1.0;
            let tau = std::f32::consts::TAU;
            *o = match kind {
                0 => 2.0 * p - 1.0,
                1 => {
                    if p < 0.5 + sh * 0.46 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                2 => 1.0 - 4.0 * (p - 0.5).abs(),
                3 => (tau * (p + sh * 0.6 * (tau * p).sin())).sin(),
                _ => {
                    let d = [0.0, -0.11, 0.107, -0.063, 0.062, -0.02, 0.02];
                    let saw = |j: usize| 2.0 * ((p * (1.0 + d[j] * sh) + j as f32 * 0.137 * sh) % 1.0) - 1.0;
                    (0..7).map(|j| saw(j) * if j == 0 { 1.0 - sp * 0.5 } else { sp * 0.6 }).sum::<f32>() * 0.42
                }
            };
        }
    }
    let pts: Vec<_> = f.iter().enumerate().map(|(i, v)| (x + w * i as f32 / (N - 1) as f32, mid - v.clamp(-1.3, 1.3) * h * 0.36)).collect();
    g.path(&pts, c, 3.5);
}
/// An outline of what the filter lets through, 20 Hz to 20 kHz.
#[allow(clippy::too_many_arguments)]
fn curve(g: &Gfx, [x, y, w, h]: [f32; 4], kind: i32, cut: f32, res: f32, hp: f32, hr: f32, c: Color32) {
    g.well(x, y, w, h);
    for (f, n) in [(100f32, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        let px = x + w * (f / 20.0).log10() / 3.0;
        g.line(px, y + 2.0, px, y + h - 2.0, rgb(0x2A2A2A), 2.0);
        g.text(n, px + 5.0, y + h - 12.0, 16.0, ink::FAINT);
    }
    // 0 low, 1 high, 2 band, 3 notch
    let sv = |r: f32, k: f32, what: u8| {
        let d = ((1.0 - r * r).powi(2) + (k * r).powi(2)).sqrt();
        match what {
            0 => 1.0 / d,
            1 => r * r / d,
            2 => k * r / d,
            _ => (1.0 - r * r).abs() / d,
        }
    };
    let hz = |v: f32| 20.0 * 1000f32.powf(v);
    let (fc, hc, k) = (hz(cut), hz(hp * 0.85), 2.0 - 1.9 * res.sqrt());
    let pts: Vec<_> = (0..=120)
        .map(|i| {
            let f = hz(i as f32 / 120.0);
            let r = f / fc;
            let mut m = match kind {
                0 | 7 => sv(r, k, 0),
                1 | 6 | 8 | 11 => sv(r, k, 0) * sv(r, 1.3, 0),
                2 => sv(r, k, 1),
                3 | 10 => sv(r, k, 1) * sv(r, 1.3, 1),
                4 | 9 => sv(r, k.max(0.3), 2),
                _ => sv(r, k, 3),
            };
            if kind == 6 || kind == 11 {
                m *= 1.0 - res * 0.35;
            }
            if hp > 0.002 {
                m *= sv(f / hc, 2.0 - 1.9 * hr.sqrt(), 1);
            }
            let db = 20.0 * (m + 1e-4).log10();
            (x + 2.0 + (w - 4.0) * i as f32 / 120.0, (y + h * 0.42 - db * h / 62.0).clamp(y + 4.0, y + h - 3.0))
        })
        .collect();
    g.area(&pts, y + h - 2.0, fade(c, 0.15));
    g.path(&pts, c, 3.5);
}
fn envelope(g: &Gfx, [x, y, w, h]: [f32; 4], [a, d, su, r]: [f32; 4], c: Color32) {
    g.well(x, y, w, h);
    let (b, t, q) = (y + h - 8.0, y + 10.0, (w - 24.0) / 3.4);
    let x0 = x + 12.0;
    let (x1, sy) = (x0 + a * q, b - (b - t) * su);
    let x2 = x1 + d * q;
    let x3 = x2 + q * 0.4;
    let x4 = x3 + r * q;
    let mut pts = vec![(x0, b)];
    let mut bend = |p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)| {
        for i in 1..=12 {
            let u = i as f32 / 12.0;
            let m = |a: f32, b: f32, c: f32| (1.0 - u) * (1.0 - u) * a + 2.0 * u * (1.0 - u) * b + u * u * c;
            pts.push((m(p0.0, p1.0, p2.0), m(p0.1, p1.1, p2.1)));
        }
    };
    bend((x0, b), (x0 + (x1 - x0) * 0.3, t + (b - t) * 0.2), (x1, t));
    bend((x1, t), (x1 + (x2 - x1) * 0.25, sy + (t - sy) * 0.15), (x2, sy));
    bend((x3, sy), (x3 + r * q * 0.25, b + (sy - b) * 0.15), (x4, b));
    g.path(&pts, c, 3.5);
    for (px, py) in [(x1, t), (x2, sy), (x3, sy)] {
        g.dot(px, py, 6.0, ink::TEXT);
    }
}
