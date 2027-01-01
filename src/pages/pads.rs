//! Sixteen big pads for fingers or buttons, and a surface that bends two values at once.
use super::Out;
use crate::engine::p;
use crate::gfx::*;
use crate::input::{self, PADS_ON};
use crate::params::{self, round};
use crate::presets;
use crate::theory::{self, Chord, NAMES, SCALES};
use crate::ui::*;
use eframe::egui::Key;

struct Pad {
    at: At,
    i: usize,
}
impl Ctl for Pad {
    fn at(&self) -> &At {
        &self.at
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let (cx, cy, i) = (self.at.cx(), self.at.cy(), self.i);
        let (c, s) = (a.color(a.s.track), &a.s);
        let (drum, chords, on) = (s.t().drum(), s.t().chords, s.is_down(i));
        let fl = if drum { s.live.flash[i] } else { 0.0 };
        let n = if drum { vec![] } else { s.pad_notes(i) };
        let root = !drum && !chords && n[0] % 12 == s.p.root;
        let base = if root { mix(ink::RAISED, c, 0.28) } else { ink::RAISED };
        g.box_r(x, y, w, h, if on { c } else { mix(base, c, fl * 0.8) }, 10.0);
        g.box_r(x + 10.0, y + h - 12.0, w - 20.0, 4.0, if drum && s.pad == i { ink::WHITE } else { fade(c, 0.7) }, 2.0);
        let (tc, dim) = (if on || fl > 0.5 { ink::DARK } else { ink::TEXT }, if on { ink::DARK } else { ink::DIM });
        if drum {
            g.text(pad_name(a, i), cx, cy, 24.0, tc).mid().bold().max(w - 16.0);
        } else if chords {
            let ch = Chord::new(i as i32 % 8, (i >= 8) as usize);
            g.text(theory::chord_name(ch, s.p.root, s.p.sc()), cx, cy - 8.0, 32.0, tc).mid().bold().max(w - 12.0);
            g.text(theory::roman(ch, s.p.sc()), cx, cy + 26.0, 21.0, dim).mid();
        } else {
            g.text(theory::name(n[0]), cx, cy, 32.0, tc).mid().bold();
        }
        let hint = if on { ink::DARK } else if a.play_mode { ink::YELLOW } else { ink::DIM };
        if a.input.pad {
            if i < PADS_ON {
                g.text(input::label(a.input.play_btn(i)), x + 12.0, y + 20.0, 17.0, hint);
            }
        } else {
            g.text(input::PAD_KEYS[i].name().trim_start_matches("Num"), x + 12.0, y + 20.0, 17.0, hint);
        }
        self.at.ring(g, a, focus, 12.0);
    }
    fn down(&self, a: &mut App, _: f32, y: f32, id: u64) {
        a.s.pad_down(id, self.i, Some((0.55 + 0.45 * (1.0 - (y - self.at.y) / self.at.h)).clamp(0.3, 1.0)));
    }
    fn up(&self, a: &mut App, _: f32, _: f32, id: u64, _: bool) {
        a.s.pad_up(id);
    }
    fn press(&self, a: &mut App) {
        let v = a.s.velocity() as f32 / 127.0;
        if a.s.t().drum() {
            a.s.pad = self.i;
            a.s.blip(&[self.i as i32], v, 220);
        } else {
            a.s.blip(&a.s.pad_notes(self.i), v, 350);
        }
        a.relayout();
    }
    fn hints(&self, _: &App) -> String {
        "A  play    VIEW  play mode, for all pads at once".into()
    }
}

/// Left-right moves one value, up-down another.
struct Xy {
    at: At,
    a: usize,
    b: usize,
}
impl Ctl for Xy {
    fn at(&self) -> &At {
        &self.at
    }
    fn turns(&self) -> bool {
        true
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let t = a.s.track;
        let (p, q) = (a.s.spec(t, self.a), a.s.spec(t, self.b));
        let (v, u) = (a.s.shown(t, self.a), a.s.shown(t, self.b));
        g.well(x, y, w, h);
        let (px, py) = (x + 14.0 + (w - 28.0) * p.norm(v), y + h - 14.0 - (h - 28.0) * q.norm(u));
        g.line(px, y + 4.0, px, y + h - 4.0, ink::LINE, 2.0);
        g.line(x + 4.0, py, x + w - 4.0, py, ink::LINE, 2.0);
        g.dot(px, py, 15.0, a.color(t));
        g.text(format!("{}  {}", p.name, p.text(v)), x + 14.0, y + h - 20.0, 20.0, ink::DIM);
        g.text(format!("{}  {}", q.name, q.text(u)), x + 14.0, y + 20.0, 20.0, ink::DIM);
        self.at.ring(g, a, focus, 6.0);
    }
    fn down(&self, a: &mut App, x: f32, y: f32, id: u64) {
        self.drag(a, x, y, id);
    }
    fn drag(&self, a: &mut App, x: f32, y: f32, _: u64) {
        let (k, t) = (&self.at, a.s.track);
        let (p, q) = (a.s.spec(t, self.a), a.s.spec(t, self.b));
        a.s.set(t, self.a, p.min + ((x - k.x - 14.0) / (k.w - 28.0)).clamp(0.0, 1.0) * p.span());
        a.s.set(t, self.b, q.min + ((k.y + k.h - 14.0 - y) / (k.h - 28.0)).clamp(0.0, 1.0) * q.span());
    }
    fn up(&self, _: &mut App, _: f32, _: f32, _: u64, _: bool) {}
    fn turn(&self, a: &mut App, d: f32) {
        let (t, k) = (a.s.track, if a.fine { self.b } else { self.a });
        a.s.set(t, k, a.s.get(t, k) + d * a.s.spec(t, k).span() / 50.0);
    }
    fn hints(&self, a: &App) -> String {
        let t = a.s.track;
        format!("R-stick  {}    Y + R-stick  {}", a.s.spec(t, self.a).name, a.s.spec(t, self.b).name)
    }
}

pub(super) fn build(a: &mut App, o: &mut Out) {
    const PW: f32 = 186.0;
    const PH: f32 = 176.0;
    for i in 0..16 {
        o.add(Pad { at: At::new(format!("pad{i}"), 8.0 + (i % 4) as f32 * PW, 200.0 + (3 - i / 4) as f32 * PH, PW - 8.0, PH - 8.0), i });
    }
    let (x, w, t) = (760.0, 512.0, a.s.track);
    let name = |or: &'static str| move |a: &App| if a.s.t().preset.is_empty() { or.into() } else { a.s.t().preset.clone() };
    a.pages.sound.seen = a.s.pad;
    if a.s.t().drum() {
        let pad = a.s.pad;
        o.add(button(At::new("kit", x, 200.0, 250.0, 56.0), name("Kit..."), kits));
        o.add(label(At::new("smp", x + 262.0, 200.0, 250.0, 56.0), "Load sample...", samples));
        for (k, i) in [p::D_TUNE, p::D_DECAY, p::D_TONE, p::D_SNAP, p::D_DRIVE, p::D_LEVEL, p::D_PAN, p::D_FILTER].into_iter().enumerate() {
            o.add(param(t, p::drum(pad, i), x + (k % 4) as f32 * 128.0, 310.0 + (k / 4) as f32 * 138.0, 128.0, 134.0));
        }
        o.add(Xy { at: At::new("xy", x, 600.0, w, 300.0), a: p::drum(pad, p::D_TUNE), b: p::drum(pad, p::D_DECAY) });
        return;
    }
    o.add(button(At::new("pre", x, 200.0, 250.0, 56.0), name("Sound..."), sounds));
    o.add(
        button(At::new("chords", x + 262.0, 200.0, 250.0, 56.0), |a| if a.s.t().chords { "Chord pads" } else { "Note pads" }.into(), |a| {
            a.s.all_up();
            a.s.t_mut().chords ^= true;
        })
        .on(ink::ORANGE, |a| a.s.t().chords),
    );
    o.add(field(At::new("root", x, 268.0, 122.0, 56.0), "Key", |a| NAMES[a.s.p.root as usize].into(), |a, d| {
        a.s.mark("key");
        a.s.p.root = (a.s.p.root + round(d)).rem_euclid(12);
    }));
    o.add(
        field(At::new("scale", x + 130.0, 268.0, 250.0, 56.0), "", |a| a.s.p.sc().name.into(), |a, d| {
            a.s.mark("key");
            a.s.p.scale = (a.s.p.scale as i32 + round(d)).rem_euclid(SCALES.len() as i32) as usize;
        })
        .open(|a| {
            let now = a.s.p.scale;
            a.choose("Scale", &SCALES.each_ref().map(|s| s.name), Some(now), |a, i| {
                a.s.mark("");
                a.s.p.scale = i;
            });
        }),
    );
    o.add(
        label(At::new("lock", x + 388.0, 268.0, 124.0, 56.0), "Lock", |a| {
            a.s.mark("");
            a.s.p.lock ^= true;
        })
        .on(ink::GREEN, |a| a.s.p.lock),
    );
    o.add(field(At::new("oct", x, 336.0, 250.0, 56.0), "Octave", |a| a.s.t().octave.to_string(), |a, d| a.s.t_mut().octave = (a.s.t().octave + round(d)).clamp(0, 7)));
    o.add(field(At::new("vel", x + 262.0, 336.0, 250.0, 56.0), "Button vel", |a| a.s.velocity().to_string(), |a, d| a.s.set_velocity(a.s.velocity() + round(d) * 5)));
    for (k, i) in [p::ARP_ON, p::ARP_MODE, p::ARP_RATE, p::ARP_OCT].into_iter().enumerate() {
        o.add(param(t, i, x + k as f32 * 128.0, 404.0, 128.0, 104.0));
    }
    o.add(Xy { at: At::new("xy", x, 524.0, w, 376.0), a: p::CUT, b: p::RES });
}
pub fn back(a: &mut App, g: &Gfx) {
    let drum = a.s.t().drum();
    if drum && a.pages.sound.seen != a.s.pad {
        a.relayout();
    }
    g.panel(752.0, 192.0, 524.0, 718.0, "", ink::ORANGE);
    if drum {
        let m = round(a.s.t().v[p::drum(a.s.pad, 0)]) as usize;
        g.text(format!("Pad {}:  {}", a.s.pad + 1, params::MODELS[m.min(17)]), 764.0, 284.0, 23.0, ink::TEXT).bold();
    }
}

// ---- lists of sounds, also used by the SOUND page ----
pub fn sounds(a: &mut App) {
    let l = &presets::SYNTH;
    let now = l.iter().position(|p| p.name == a.s.t().preset);
    a.menu(format!("Sound for {}", a.s.t().name), l.iter().map(|p| format!("{}:  {}", p.group, p.name)).collect(), now, |a, i| {
        a.s.preset(l[i].name);
        let n = (a.s.t().octave + 1) * 12 + a.s.p.root;
        a.s.blip(&[n], 0.8, 500);
    });
}
pub fn kits(a: &mut App) {
    let l: Vec<&str> = presets::kits().collect();
    let now = l.iter().position(|n| *n == a.s.t().preset);
    a.choose("Drum kit", &l.clone(), now, move |a, i| a.s.preset(l[i]));
}
pub fn samples(a: &mut App) {
    let (l, pad) = (a.s.samples.names(), a.s.pad);
    let now = a.s.t().samples[pad].as_ref().and_then(|n| l.iter().position(|x| x == n)).map(|i| i + 2);
    let items = ["Import a file...", "Back to a drum sound"].into_iter().chain(l.iter().map(|n| n.trim_end_matches(".wav"))).map(String::from).collect();
    a.menu(format!("Pad {}: sample", pad + 1), items, now, move |a, i| match i {
        0 => {
            if let Some(f) = a.file_to_open("Choose a sound", "Audio", &["wav", "aif", "aiff", "mp3", "flac", "ogg", "m4a", "mp4", "aac", "caf"]) {
                a.s.import(f, pad);
            }
        }
        1 => {
            a.s.set_sample(pad, None);
            a.s.set(a.s.track, p::drum(pad, 0), params::KIT[pad].0 as f32);
        }
        _ => {
            a.s.set_sample(pad, Some(l[i - 2].clone()));
            a.s.blip(&[pad as i32], 0.7, 220);
        }
    });
}
const _: Key = Key::A;
