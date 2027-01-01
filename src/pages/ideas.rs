//! Makers for chords, melodies, bass lines and grooves. Results can be heard before they go into a clip.
use super::Out;
use crate::engine::{BAR, PPQ, p};
use crate::gfx::*;
use crate::model::{Clip, Note};
use crate::params::{self, round};
use crate::rng::Random;
use crate::theory::{self, Chord, Mood, NAMES, SCALES};
use crate::ui::*;
use std::cell::Cell;

pub struct State {
    tab: usize,
    made: Vec<Note>,
    bars: i32,
    seed: i32,
    hear: bool,
    heard_on: Option<(usize, usize)>,
    style: usize,
    kind: Option<usize>,
    rhythm: usize,
    open: bool,
    oct: i32,
    mood: Mood,
    moct: i32,
    bstyle: usize,
    boct: i32,
    groove: usize,
    busy: f32,
}
impl Default for State {
    fn default() -> Self {
        State {
            tab: 0,
            made: vec![],
            bars: 4,
            seed: 1,
            hear: false,
            heard_on: None,
            style: 0,
            kind: None,
            rhythm: 0,
            open: false,
            oct: 3,
            mood: Mood { density: 0.55, leaps: 0.35, repeat: 0.75 },
            moct: 4,
            bstyle: 0,
            boct: 1,
            groove: 0,
            busy: 0.5,
        }
    }
}
const TABS: [&str; 4] = ["Chords", "Melody", "Bass", "Groove"];

fn make(a: &mut App) {
    let (q, n) = (&a.s.p, &mut a.pages.ideas);
    let (ch, root, sc) = (&q.chords, q.root, q.sc());
    n.made = match n.tab {
        0 => {
            n.bars = ch.len() as i32;
            theory::chord_notes(ch, n.rhythm, root, sc, n.oct, n.open)
        }
        1 => theory::melody(ch, n.bars, n.mood, n.moct, root, sc, n.seed),
        2 => theory::bass(ch, n.bars, n.bstyle, n.boct, root, sc, n.seed),
        _ => theory::drums(n.groove, n.bars, n.busy, n.seed),
    };
    if n.hear {
        send(a);
    }
}
fn result(a: &App) -> Clip {
    let n = &a.pages.ideas;
    Clip::new(n.bars * BAR, n.made.iter().map(|n| n.at(n.start)).collect())
}
fn send(a: &mut App) {
    let c = result(a);
    a.s.preview(Some(&c));
}
fn roll(a: &mut App) {
    a.pages.ideas.seed = Random::fresh().range(1, 100000);
    if a.pages.ideas.tab == 0 {
        a.s.mark("");
        progression(a);
    }
    make(a);
}
fn progression(a: &mut App) {
    let n = &a.pages.ideas;
    a.s.p.chords = theory::progression(n.style, a.s.p.chords.len(), n.kind, a.s.p.sc(), n.seed);
}
/// Grooves go to drum tracks, everything else to synth tracks.
fn fits(a: &App) -> bool {
    a.s.t().drum() == (a.pages.ideas.tab == 3)
}
fn listen(a: &mut App, on: bool) {
    if on && !fits(a) {
        return a.s.say(if a.pages.ideas.tab == 3 { "Choose a drum track for grooves (LT / RT)" } else { "Choose a synth track for notes (LT / RT)" });
    }
    a.pages.ideas.hear = on;
    if on { send(a) } else { a.s.preview(None) }
}
fn write(a: &mut App) {
    if !fits(a) {
        return listen(a, true);
    }
    fn go(a: &mut App) {
        let (t, k) = (a.s.track, a.s.slot[a.s.track]);
        a.pages.ideas.hear = false;
        a.s.previewing = false;
        let c = result(a);
        a.s.put_clip(t, k, Some(c));
        a.s.say(format!("Written to {}, scene {}", a.s.t().name, k + 1));
        if a.s.live.playing && !a.s.p.song_mode {
            a.s.launch(t, Some(k));
        }
    }
    let (t, k) = (a.s.track, a.s.slot[a.s.track]);
    if a.s.clip().is_none_or(|c| c.notes.is_empty()) {
        return go(a);
    }
    a.choose(format!("Scene {} already has notes", k + 1), &["Replace them", "Use the next empty scene", "Cancel"], None, move |a, i| match i {
        0 => go(a),
        1 => match a.s.t().clips.iter().position(Option::is_none) {
            None => a.s.say("No empty scene left"),
            Some(e) => {
                if a.pages.ideas.hear {
                    listen(a, false);
                }
                a.s.slot[t] = e;
                let c = result(a);
                a.s.put_clip(t, e, Some(c));
                a.s.say(format!("Written to scene {}", e + 1));
            }
        },
        _ => {}
    });
}

/// A field that makes the result anew after each change.
fn num(k: &str, x: f32, y: f32, w: f32, l: &'static str, t: impl Fn(&App) -> String + 'static, f: impl Fn(&mut App, i32) + 'static) -> Field {
    field(At::new(k, x, y, w, 60.0), l, t, move |a, d| {
        f(a, round(d));
        make(a);
    })
}
fn pick(k: &str, x: f32, y: f32, w: f32, l: &'static str, names: Vec<&'static str>, get: fn(&App) -> usize, set: fn(&mut App, usize)) -> Field {
    let (n, all) = (names.len() as i32, names.clone());
    num(k, x, y, w, l, move |a| names[get(a)].into(), move |a, d| set(a, (get(a) as i32 + d).rem_euclid(n) as usize)).open(move |a| {
        let now = get(a);
        a.choose(l, &all, Some(now), move |a, i| {
            set(a, i);
            make(a);
        });
    })
}
fn pct(k: &str, x: f32, y: f32, w: f32, l: &'static str, of: fn(&mut State) -> &mut f32, get: fn(&State) -> f32) -> Field {
    num(k, x, y, w, l, move |a| format!("{}%", round(get(&a.pages.ideas) * 100.0)), move |a, d| {
        let v = of(&mut a.pages.ideas);
        *v = (*v + d as f32 * 0.05).clamp(0.0, 1.0);
    })
}

/// One chord of the progression.
struct Card {
    at: At,
    i: usize,
    acc: Acc,
    ly: Cell<f32>,
    moved: Cell<bool>,
}
impl Card {
    fn set(&self, a: &mut App, c: Chord) {
        a.s.mark(&format!("chord{}", self.i));
        a.s.p.chords[self.i] = c;
        make(a);
        if !a.s.live.playing && !a.s.t().drum() {
            let n = theory::chord(c, a.s.p.root, a.s.p.sc(), a.pages.ideas.oct);
            a.s.blip(&n, 0.7, 500);
        }
    }
}
impl Ctl for Card {
    fn at(&self) -> &At {
        &self.at
    }
    fn turns(&self) -> bool {
        true
    }
    fn opens(&self, _: &App) -> bool {
        true
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let (x, y, w, h) = (self.at.x, self.at.y, self.at.w, self.at.h);
        let (s, q) = (&a.s, &a.s.p);
        let Some(c) = q.chords.get(self.i) else { return };
        let on = s.live.playing && a.pages.ideas.hear && (s.live.clip_pos[s.track] / BAR as f32) as usize % q.chords.len() == self.i;
        g.box_r(x, y, w, h, if on { ink::ORANGE } else if a.hover(&self.at) { rgb(0x414141) } else { ink::RAISED }, 8.0);
        let (tc, dim) = if on { (ink::DARK, ink::DARK) } else { (ink::TEXT, ink::DIM) };
        g.text(theory::chord_name(*c, q.root, q.sc()), self.at.cx(), self.at.cy() - 12.0, if w * g.v.kx < 180.0 { 28.0 } else { 36.0 }, tc).mid().bold().max(w - 12.0);
        g.text(theory::roman(*c, q.sc()), self.at.cx(), self.at.cy() + 30.0, 22.0, dim).mid();
        g.text(format!("bar {}", self.i + 1), x + 12.0, y + 20.0, 17.0, if on { ink::DARK } else { ink::FAINT });
        self.at.ring(g, a, focus, 10.0);
    }
    fn turn(&self, a: &mut App, d: f32) {
        let q = self.acc.add(if d.abs() >= 1.0 { d } else { d * 0.2 });
        if q != 0 {
            let c = a.s.p.chords[self.i];
            self.set(a, Chord { degree: (c.degree + q).rem_euclid(7), ..c });
        }
    }
    fn press(&self, a: &mut App) {
        let q = &a.s.p;
        let (root, sc, now, i) = (q.root, q.sc(), q.chords[self.i], self.i);
        let prev = i.checked_sub(1).map(|i| q.chords[i]);
        let good: &[i32] = prev.map_or(&[0, 5, 3], |p| theory::next_chords(p.degree, theory::minor(sc)));
        let order: Vec<i32> = good.iter().copied().chain((0..7).filter(|d| !good.contains(d))).collect();
        let title = prev.map_or("First chord".into(), |p| format!("After {}, best first", theory::chord_name(p, root, sc)));
        let items = order
            .iter()
            .enumerate()
            .map(|(k, d)| format!("{}   {}{}", theory::chord_name(Chord::new(*d, now.kind), root, sc), theory::roman(Chord::triad(*d), sc), if k < 2 { "   *" } else { "" }))
            .chain(theory::CHORDS.iter().map(|n| format!("Make it: {n}")))
            .collect();
        let sel = order.iter().position(|d| *d == now.degree.rem_euclid(7));
        a.menu(title, items, sel, move |a, k| {
            let c = if k < 7 { Chord { degree: order[k], ..now } } else { Chord { kind: k - 7, ..now } };
            if let Some(Some(card)) = a.ctl(&format!("ch{i}")).map(|_| Some(Card { at: At::new("", 0.0, 0.0, 0.0, 0.0), i, acc: Acc::default(), ly: Cell::default(), moved: Cell::default() })) {
                card.set(a, c);
            }
        });
    }
    fn down(&self, _: &mut App, _: f32, y: f32, _: u64) {
        self.ly.set(y);
        self.moved.set(false);
    }
    fn drag(&self, a: &mut App, _: f32, y: f32, _: u64) {
        let d = self.ly.get() - y;
        if d.abs() > 30.0 {
            self.ly.set(y);
            self.moved.set(true);
            self.turn(a, d.signum());
        }
    }
    fn up(&self, a: &mut App, _: f32, _: f32, _: u64, inside: bool) {
        if inside && !self.moved.get() {
            self.press(a);
        }
    }
    fn hints(&self, _: &App) -> String {
        "A  suggestions for this chord    R-stick or A + L/R  change".into()
    }
}

pub(super) fn build(a: &mut App, o: &mut Out) {
    const ROW: f32 = 276.0;
    for (i, n) in TABS.iter().enumerate() {
        o.add(
            label(At::new(format!("tab{i}"), 8.0 + i as f32 * 168.0, 198.0, 162.0, 54.0), n, move |a| {
                if a.pages.ideas.hear {
                    listen(a, false);
                }
                a.pages.ideas.tab = i;
                make(a);
                a.relayout();
            })
            .on(ink::ORANGE, move |a| a.pages.ideas.tab == i),
        );
    }
    o.add(num("root", 690.0, 198.0, 130.0, "Key", |a| NAMES[a.s.p.root as usize].into(), |a, d| {
        a.s.mark("key");
        a.s.p.root = (a.s.p.root + d).rem_euclid(12);
    }));
    o.add(pick("scale", 828.0, 198.0, 290.0, "Scale", SCALES.iter().map(|s| s.name).collect(), |a| a.s.p.scale, |a, i| {
        a.s.mark("key");
        a.s.p.scale = i;
    }));
    o.add(
        label(At::new("lock", 1126.0, 198.0, 146.0, 60.0), "Lock", |a| {
            a.s.mark("");
            a.s.p.lock ^= true;
            a.s.say(if a.s.p.lock { "Pads and piano roll stay in the scale" } else { "All twelve notes" });
        })
        .on(ink::GREEN, |a| a.s.p.lock),
    );
    let tab = a.pages.ideas.tab;
    match tab {
        0 => {
            o.add(pick("style", 20.0, ROW, 300.0, "Style", theory::STYLE_NAMES.to_vec(), |a| a.pages.ideas.style, |a, i| {
                a.pages.ideas.style = i;
                a.s.mark("style");
                progression(a);
            }));
            o.add(pick("type", 328.0, ROW, 260.0, "Colour", [&["By style"][..], &theory::CHORDS].concat(), |a| a.pages.ideas.kind.map_or(0, |k| k + 1), |a, i| {
                let n = &mut a.pages.ideas;
                n.kind = i.checked_sub(1);
                let k = n.kind.unwrap_or(theory::STYLES[n.style].kind);
                a.s.mark("type");
                a.s.p.chords.iter_mut().for_each(|c| c.kind = k);
            }));
            o.add(pick("rhy", 596.0, ROW, 240.0, "Rhythm", theory::RHYTHMS.to_vec(), |a| a.pages.ideas.rhythm, |a, i| a.pages.ideas.rhythm = i));
            o.add(pick("open", 844.0, ROW, 220.0, "Voicing", vec!["Close", "Open"], |a| a.pages.ideas.open as usize, |a, i| a.pages.ideas.open = i == 1));
            o.add(num("oct", 1072.0, ROW, 188.0, "Octave", |a| a.pages.ideas.oct.to_string(), |a, d| a.pages.ideas.oct = (a.pages.ideas.oct + d).clamp(1, 6)));
            let n = a.s.p.chords.len().min(8);
            let w = 1240.0 / n.max(4) as f32;
            for i in 0..n {
                o.add(Card { at: At::new(format!("ch{i}"), 20.0 + i as f32 * w, 356.0, w - 8.0, 150.0), i, acc: Acc::default(), ly: Cell::default(), moved: Cell::default() });
            }
            o.add(field(At::new("count", 20.0, 842.0, 210.0, 62.0), "Chords", |a| a.s.p.chords.len().to_string(), |a, d| {
                let old = a.s.p.chords.clone();
                let n = step_in(&[2, 4, 8], old.len() as i32, d, 1) as usize;
                if n != old.len() {
                    a.s.mark("");
                    a.s.p.chords = old.iter().copied().cycle().take(n).collect();
                    make(a);
                    a.relayout();
                }
            }));
        }
        1 => {
            o.add(pct("dens", 20.0, ROW, 300.0, "Busy", |s| &mut s.mood.density, |s| s.mood.density));
            o.add(pct("leap", 328.0, ROW, 300.0, "Leaps", |s| &mut s.mood.leaps, |s| s.mood.leaps));
            o.add(pct("rep", 636.0, ROW, 300.0, "Repeat", |s| &mut s.mood.repeat, |s| s.mood.repeat));
            o.add(num("moct", 944.0, ROW, 316.0, "Octave", |a| a.pages.ideas.moct.to_string(), |a, d| a.pages.ideas.moct = (a.pages.ideas.moct + d).clamp(2, 7)));
        }
        2 => {
            o.add(pick("bstyle", 20.0, ROW, 400.0, "Style", theory::BASSES.to_vec(), |a| a.pages.ideas.bstyle, |a, i| a.pages.ideas.bstyle = i));
            o.add(num("boct", 428.0, ROW, 300.0, "Octave", |a| a.pages.ideas.boct.to_string(), |a, d| a.pages.ideas.boct = (a.pages.ideas.boct + d).clamp(0, 4)));
        }
        _ => {
            o.add(pick("groove", 20.0, ROW, 400.0, "Style", theory::GROOVES.to_vec(), |a| a.pages.ideas.groove, |a, i| a.pages.ideas.groove = i));
            o.add(pct("busy", 428.0, ROW, 300.0, "Busy", |s| &mut s.busy, |s| s.busy));
        }
    }
    if tab > 0 {
        o.add(num("bars", 20.0, 842.0, 210.0, "Bars", |a| a.pages.ideas.bars.to_string(), |a, d| a.pages.ideas.bars = step_in(&[1, 2, 4, 8], a.pages.ideas.bars, d as f32, 2)));
    }
    o.add(label(At::new("new", 240.0, 842.0, 260.0, 62.0), "New idea", roll).on(ink::YELLOW, |_| true).size(25.0));
    o.add(
        button(At::new("hear", 510.0, 842.0, 250.0, 62.0), |a| if a.pages.ideas.hear { "Stop listening" } else { "Listen" }.into(), |a| listen(a, !a.pages.ideas.hear))
            .on(ink::GREEN, |a| a.pages.ideas.hear)
            .size(25.0),
    );
    o.add(button(At::new("write", 770.0, 842.0, 490.0, 62.0), |a| format!("Write to {}, scene {}", a.s.t().name, a.s.slot[a.s.track] + 1), write).on(ink::ORANGE, fits).size(24.0));
}
pub fn back(a: &mut App, g: &Gfx) {
    let n = &a.pages.ideas;
    let (s, drums) = (&a.s, n.tab == 3);
    g.panel(8.0, 264.0, 1264.0, 648.0, "", ink::ORANGE);
    let y = if n.tab == 0 { 520.0 } else { 352.0 };
    let h = 828.0 - y;
    g.well(20.0, y, 1240.0, h);
    let left = if drums { 140.0 } else { 24.0 };
    let w = (1256.0 - left) / (n.bars * BAR) as f32;
    for b in 0..n.bars * 4 {
        let x = left + (b * PPQ) as f32 * w;
        g.line(x, y + 2.0, x, y + h - 2.0, if b % 4 == 0 { rgb(0x484848) } else { rgb(0x242424) }, if b % 4 == 0 { 2.0 } else { 1.0 });
    }
    let pitches = || n.made.iter().map(|n| n.pitch);
    let lo = if drums { 0 } else { pitches().min().unwrap_or(60) - 1 };
    let hi = if drums { 15 } else { (lo + 14).max(pitches().max().unwrap_or(60) + 1) };
    let rh = (h - 16.0) / (hi - lo + 1) as f32;
    for k in &n.made {
        let (px, py) = (left + k.start as f32 * w, y + 8.0 + if drums { k.pitch } else { hi - k.pitch } as f32 * rh);
        let wide = k.len as f32 * w;
        g.box_r(px + 1.0, py, (wide - 2.0).max(5.0), (rh - 2.0).max(3.0), mix(ink::BG, a.color(s.track), 0.4 + 0.6 * k.vel as f32 / 127.0), 2.0);
        if n.tab == 1 && rh > 15.0 && wide > 44.0 {
            g.text(theory::name(k.pitch), px + 6.0, py + rh / 2.0, rh.min(18.0), ink::DARK).bold();
        }
    }
    if drums {
        let used: std::collections::BTreeSet<i32> = pitches().collect();
        for q in used {
            let m = round(s.t().v[p::drum(q as usize, 0)]).clamp(0, 17) as usize;
            g.text(params::MODELS[m], 30.0, y + 8.0 + (q as f32 + 0.5) * rh, 17.0, ink::DIM);
        }
    }
    if n.hear && s.live.playing {
        let px = left + s.live.clip_pos[s.track] * w;
        g.line(px, y + 2.0, px, y + h - 2.0, ink::WHITE, 2.5);
    }
    if !fits(a) {
        g.text(if drums { "Grooves need a drum track" } else { "Notes need a synth track" }, 640.0, y + 24.0, 20.0, ink::YELLOW).mid();
    }
}
/// Listening ends when another clip or track is chosen.
pub fn over(a: &mut App) {
    let now = (a.s.track, a.s.slot[a.s.track]);
    let n = &mut a.pages.ideas;
    if !n.hear {
        n.heard_on = None;
    } else if let Some((t, k)) = n.heard_on.filter(|h| *h != now) {
        n.hear = false;
        n.heard_on = None;
        a.s.previewing = false;
        a.s.push_clip(t, k);
    } else {
        n.heard_on = Some(now);
    }
}
pub fn enter(a: &mut App) {
    let (drum, tab) = (a.s.t().drum(), &mut a.pages.ideas.tab);
    if drum != (*tab == 3) {
        *tab = if drum { 3 } else { 0 };
    }
    make(a);
}
pub fn leave(a: &mut App) {
    if a.pages.ideas.hear {
        listen(a, false);
    }
}
