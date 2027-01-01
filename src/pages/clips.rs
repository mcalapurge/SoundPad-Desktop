//! Ableton-style clip launcher: a column per track, a row per scene.
use super::Out;
use crate::engine::{BAR, PPQ, SCENES, TRACKS};
use crate::gfx::*;
use crate::input::Act;
use crate::model::{Block, Clip};
use crate::params::round;
use crate::ui::*;

#[derive(Default)]
pub struct State {
    off: usize,
    board: Option<Clip>,
}
const CW: f32 = 141.0;
const ROW: f32 = 62.0;
const Y0: f32 = 188.0;
const QN: [&str; 5] = ["Now", "Beat", "1 bar", "2 bars", "4 bars"];
const QV: [i32; 5] = [0, PPQ, BAR, BAR * 2, BAR * 4];

struct Cell {
    at: At,
    t: usize,
    sc: usize,
}
impl Cell {
    fn clip<'a>(&self, a: &'a App) -> Option<&'a Clip> {
        a.s.p.tracks[self.t].clips[self.sc].as_ref()
    }
}
impl Ctl for Cell {
    fn at(&self) -> &At {
        &self.at
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let (cx, cy) = (self.at.cx(), self.at.cy());
        let (col, l) = (a.color(self.t), &a.s.live);
        let sel = a.s.track == self.t && a.s.slot[self.t] == self.sc;
        let on = l.slot[self.t] == self.sc as i32 && !a.s.p.song_mode;
        match self.clip(a) {
            None => {
                g.rbox(x, y, w, h, if a.hover(&self.at) { rgb(0x2C2C2C) } else { rgb(0x222222) });
                if sel { _ = g.text("+ new", cx, cy, 20.0, ink::DIM).mid() } else { g.block(x + g.dx(16.0), cy, 8.0, 8.0, ink::LINE, 0.0) }
            }
            Some(c) => {
                g.rbox(x, y, w, h, if on { col } else { mix(col, ink::BG, if a.hover(&self.at) { 0.25 } else { 0.38 }) });
                if l.queued[self.t] == self.sc as i32 && a.s.now() / 200 % 2 == 0 {
                    g.frame(x, y, w, h, ink::TEXT, 3.0, 4.0);
                }
                let (from, b) = (x + 30.0, w - 36.0);
                if let Some((lo, hi)) = c.range() {
                    let hi = hi.max(lo + 6);
                    let k = b / c.len as f32;
                    for n in c.notes.iter().filter(|n| n.start < c.len) {
                        let ny = y + 8.0 + (h - 24.0) * (hi - n.pitch) as f32 / (hi - lo) as f32;
                        g.flat(from + n.start as f32 * k, ny, (n.len.min(c.len - n.start) as f32 * k - 1.0).max(2.5), 4.0, fade(rgb(0x101010), 0.69));
                    }
                }
                let playing = on && l.playing;
                g.tri(x + 15.0, cy, 9.0, 0, if playing { rgb(0x0C5A12) } else { ink::DARK });
                if playing {
                    g.box_r(x + 3.0, y + h - 7.0, (w - 6.0) * (l.clip_pos[self.t] / c.len as f32).clamp(0.0, 1.0), 4.0, ink::WHITE, 1.0);
                }
            }
        }
        if sel {
            g.frame(x, y, w, h, ink::WHITE, 2.0, 4.0);
        }
        self.at.ring(g, a, focus, 6.0);
    }
    fn press(&self, a: &mut App) {
        let was = a.s.track == self.t && a.s.slot[self.t] == self.sc;
        a.s.slot[self.t] = self.sc;
        a.s.select(self.t);
        if self.clip(a).is_some() {
            if a.s.p.song_mode {
                a.s.set_song(false);
            }
            a.s.launch(self.t, Some(self.sc));
            if !a.s.live.playing {
                a.s.play(0);
            }
        } else if was {
            a.s.edit("", |_| {});
            return a.goto("NOTES");
        }
        a.relayout();
    }
    fn alt(&self, a: &mut App) {
        if self.clip(a).is_some() {
            a.s.slot[self.t] = self.sc;
            a.s.select(self.t);
            a.s.put_clip(self.t, self.sc, None);
            a.s.say("Clip deleted (Undo brings it back)");
        }
    }
    fn hints(&self, a: &App) -> String {
        if self.clip(a).is_none() { "A  select, again for a new clip    Y  menu" } else { "A  launch    Y  menu    X  delete" }.into()
    }
}
/// Track and scene of the chosen cell.
fn cell(a: &App) -> Option<(usize, usize)> {
    let c = a.focused()?;
    let (t, s) = c.at().key.strip_prefix('c')?.split_once('.')?;
    Some((t.parse().ok()?, s.parse().ok()?))
}
pub fn options(a: &mut App) -> bool {
    let Some((t, sc)) = cell(a) else { return false };
    a.s.slot[t] = sc;
    a.s.select(t);
    if a.s.clip().is_none() {
        a.choose("Empty clip", &["New clip", "Paste"], None, |a, i| {
            if i == 0 {
                edit_notes(a);
            } else {
                paste(a);
            }
        });
        return true;
    }
    let title = format!("{}, scene {}", a.s.t().name, sc + 1);
    a.choose(title, &["Edit notes", "Copy", "Paste over", "Duplicate below", "Double length", "Delete"], None, move |a, i| match i {
        0 => a.goto("NOTES"),
        1 => copy(a),
        2 => paste(a),
        3 => duplicate(a),
        4 => double(a),
        _ => a.s.put_clip(t, sc, None),
    });
    true
}
fn edit_notes(a: &mut App) {
    if a.s.clip().is_none() {
        a.s.edit("", |_| {});
    }
    a.goto("NOTES");
}
fn copy(a: &mut App) {
    a.pages.clips.board = a.s.clip().cloned();
    a.s.say(if a.pages.clips.board.is_none() { "This place is empty" } else { "Clip copied" });
}
fn paste(a: &mut App) {
    match a.pages.clips.board.clone() {
        Some(c) => a.s.put_clip(a.s.track, a.s.slot[a.s.track], Some(c)),
        None => a.s.say("Copy a clip first"),
    }
}
fn duplicate(a: &mut App) {
    let Some(c) = a.s.clip().cloned() else { return };
    let t = a.s.track;
    let Some(k) = (a.s.slot[t] + 1..SCENES).find(|k| a.s.p.tracks[t].clips[*k].is_none()) else { return a.s.say("No empty place below") };
    a.s.put_clip(t, k, Some(c));
    a.s.slot[t] = k;
    a.s.say(format!("Copied to scene {}", k + 1));
    let off = &mut a.pages.clips.off;
    *off = (*off).max(k.saturating_sub(7));
    a.focus[0] = format!("c{t}.{k}");
}
fn double(a: &mut App) {
    a.s.edit_old("", |c| {
        if c.len <= BAR * 8 {
            c.double()
        }
    });
}
fn to_song(a: &mut App) {
    let sc = a.s.slot[a.s.track];
    let Some(n) = a.s.p.tracks.iter().filter_map(|t| Some(t.clips[sc].as_ref()?.len / BAR)).max() else { return a.s.say(format!("Scene {} is empty", sc + 1)) };
    let bar = a.s.p.song_bars();
    a.s.edit_song("", |p| {
        for t in p.tracks.iter_mut().filter(|t| t.clips[sc].is_some()) {
            t.blocks.push(Block { bar, bars: n.max(4), clip: sc });
        }
    });
    a.s.say(format!("Scene {} added to the song at bar {}", sc + 1, bar + 1));
}

pub(super) fn build(a: &mut App, o: &mut Out) {
    let off = a.pages.clips.off;
    let last = 6.0 + 8.0 * CW;
    let x = |t: usize| 6.0 + t as f32 * CW;
    for t in 0..TRACKS {
        let rename = move |a: &mut App| {
            if a.s.track != t {
                return a.s.select(t);
            }
            let now = a.s.p.tracks[t].name.clone();
            a.ask_text("Track name", &now, move |a, n| {
                a.s.mark("");
                a.s.p.tracks[t].name = n;
            });
        };
        o.add(button(At::new(format!("t{t}"), x(t), 138.0, CW - 5.0, 46.0), move |a| a.s.p.tracks[t].name.clone(), rename).on(a.color(t), move |a| a.s.track == t).size(20.0).hint("A  select, again to rename"));
    }
    o.add(label(At::new("stopall", last, 138.0, 138.0, 46.0), "Stop all", |a| a.s.stop_all()).size(20.0));
    for r in 0..8 {
        let (sc, y) = (r + off, Y0 + r as f32 * ROW);
        for t in 0..TRACKS {
            o.add(Cell { at: At::new(format!("c{t}.{sc}"), x(t), y, CW - 5.0, ROW - 5.0), t, sc });
        }
        o.add(
            label(At::new(format!("s{sc}"), last, y, 138.0, ROW - 5.0), &format!("   Scene {}", sc + 1), move |a| a.s.scene(sc))
                .size(20.0)
                .hint("A  launch the whole row")
                .icon(|g, _, t| g.tri(t.x + 16.0, t.cy(), 8.0, 0, ink::GREEN)),
        );
    }
    let y = Y0 + 8.0 * ROW;
    for t in 0..TRACKS {
        o.add(
            label(At::new(format!("x{t}"), x(t), y, CW - 5.0, 44.0), "", move |a| a.s.launch(t, None))
                .hint("A  stop this track")
                .icon(move |g, a, k| g.block(k.cx(), k.cy(), 16.0, 16.0, if a.s.live.slot[t] >= 0 { ink::TEXT } else { ink::FAINT }, 1.0)),
        );
    }
    o.add(label(At::new("more", last, y, 138.0, 44.0), if off == 0 { "Scenes 9-16" } else { "Scenes 1-8" }, |a| {
        a.pages.clips.off = if a.pages.clips.off == 0 { 8 } else { 0 };
        a.relayout();
    }).size(20.0));
    let bw = 1268.0 / 7.0;
    let all: [(&str, &str, fn(&mut App)); 7] = [
        ("edit", "Edit notes", edit_notes),
        ("copy", "Copy", copy),
        ("paste", "Paste", paste),
        ("dup", "Duplicate", duplicate),
        ("dbl", "Double", double),
        ("del", "Delete", |a| {
            if a.s.clip().is_some() {
                a.s.put_clip(a.s.track, a.s.slot[a.s.track], None)
            }
        }),
        ("song", "Scene to song", to_song),
    ];
    for (i, (k, l, f)) in all.into_iter().enumerate() {
        o.add(label(At::new(k, 6.0 + i as f32 * bw, 840.0, bw - 6.0, 60.0), l, f));
    }
    let bars = |a: &App| a.s.clip().map_or("-".into(), |c| format!("{} bar{}", c.len / BAR, if c.len > BAR { "s" } else { "" }));
    o.add(field(At::new("len", 560.0, 774.0, 230.0, 54.0), "Length", bars, |a, d| a.s.edit_old("len", |c| c.resize((c.len / BAR + round(d)).clamp(1, 16) * BAR))));
    let qi = |a: &App| QV.iter().position(|q| *q == a.s.p.quant).unwrap_or(0);
    o.add(
        field(At::new("quant", 800.0, 774.0, 250.0, 54.0), "Launch", move |a| QN[qi(a)].into(), move |a, d| a.s.set_quant(QV[(qi(a) as i32 + round(d)).clamp(0, 4) as usize]))
            .open(move |a| a.choose("Clips start at the next", &QN, Some(qi(a)), |a, i| a.s.set_quant(QV[i]))),
    );
    o.add(
        label(At::new("col", 1060.0, 774.0, 214.0, 54.0), "Track colour", |a| {
            a.s.mark("");
            let t = a.s.t_mut();
            t.color = (t.color + 1) % 16;
            a.relayout();
        })
        .on(a.color(a.s.track), |_| true),
    );
}
pub fn back(a: &mut App, g: &Gfx) {
    g.panel(6.0, 744.0, 1268.0, 168.0, "", ink::ORANGE);
    g.dot(30.0, 776.0, 8.0, a.color(a.s.track));
    g.text(format!("{}   scene {}", a.s.t().name, a.s.slot[a.s.track] + 1), 48.0, 776.0, 26.0, ink::TEXT).bold().max(480.0);
    let about = match a.s.clip() {
        None => "Empty".into(),
        Some(c) if c.lanes.is_empty() => format!("{} notes", c.notes.len()),
        Some(c) => format!("{} notes, {} automation", c.notes.len(), c.lanes.len()),
    };
    g.text(about, 48.0, 810.0, 21.0, ink::DIM);
}
pub fn act(a: &mut App, x: Act) -> bool {
    let Some((t, sc)) = cell(a) else { return false };
    let off = a.pages.clips.off;
    let to = match x {
        Act::Fine => return options(a),
        Act::Down if sc == off + 7 && off < 8 => {
            a.pages.clips.off += 1;
            sc + 1
        }
        Act::Up if sc == off && off > 0 => {
            a.pages.clips.off -= 1;
            sc - 1
        }
        _ => return false,
    };
    a.focus[0] = format!("c{t}.{to}");
    a.relayout();
    true
}
