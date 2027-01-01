//! The timeline: clips placed as blocks, one row per track.
use super::Out;
use crate::engine::{BAR, SCENES, TRACKS};
use crate::gfx::*;
use crate::input::Act;
use crate::model::{Block, Track};
use crate::params::round;
use crate::ui::*;

pub struct State {
    bars: i32,
    view: i32,
    cur: i32,
    last_len: i32,
    // the finger
    t: usize,
    /// Start bar of the block that is being dragged.
    hold: Option<i32>,
    from: i32,
    b0: i32,
    n0: i32,
    v0: i32,
    x0: f32,
    edge: bool,
    moved: bool,
    ruler: bool,
    // the button
    held: bool,
    used: bool,
    acc: Acc,
}
impl Default for State {
    fn default() -> Self {
        State { bars: 32, view: 0, cur: 0, last_len: 4, t: 0, hold: None, from: 0, b0: 0, n0: 0, v0: 0, x0: 0.0, edge: false, moved: false, ruler: false, held: false, used: false, acc: Acc::default() }
    }
}
const GX: f32 = 130.0;
const GY: f32 = 244.0;
const ROW: f32 = 82.0;
const END: f32 = 1274.0;
const ZOOM: [i32; 4] = [16, 32, 64, 128];

impl State {
    fn bw(&self) -> f32 {
        (END - GX) / self.bars as f32
    }
    fn bar(&self, x: f32) -> i32 {
        self.view + ((x - GX) / self.bw()).floor() as i32
    }
    fn follow(&mut self) {
        if self.cur < self.view {
            self.view = self.cur / 4 * 4;
        }
        if self.cur >= self.view + self.bars {
            self.view = (self.cur - self.bars) / 4 * 4 + 4;
        }
    }
}
fn at(a: &App, t: usize, bar: i32) -> Option<Block> {
    a.s.p.tracks[t].blocks.iter().find(|b| bar >= b.bar && bar < b.end()).cloned()
}
/// Whether `n` bars from `bar` are free, not counting the block that starts at `but`.
fn free(t: &Track, but: Option<i32>, bar: i32, n: i32) -> bool {
    bar >= 0 && n >= 1 && !t.blocks.iter().any(|b| Some(b.bar) != but && b.bar < bar + n && b.end() > bar)
}
/// Moves the block that starts at `bar` and returns where it is now.
fn shift(a: &mut App, t: usize, b: &Block, d: i32) -> i32 {
    if d == 0 || !free(&a.s.p.tracks[t], Some(b.bar), b.bar + d, b.bars) {
        return b.bar;
    }
    let bar = b.bar;
    a.s.edit_song(&format!("mv{t}"), |p| p.tracks[t].blocks.iter_mut().filter(|b| b.bar == bar).for_each(|b| b.bar += d));
    bar + d
}
fn size(a: &mut App, t: usize, b: &Block, n: i32) {
    if n != b.bars && (1..=256).contains(&n) && free(&a.s.p.tracks[t], Some(b.bar), b.bar, n) {
        let bar = b.bar;
        a.s.edit_song(&format!("sz{t}"), |p| p.tracks[t].blocks.iter_mut().filter(|b| b.bar == bar).for_each(|b| b.bars = n));
        a.pages.song.last_len = n;
    }
}
fn clips(a: &App, t: usize) -> Vec<usize> {
    (0..SCENES).filter(|i| a.s.p.tracks[t].clips[*i].is_some()).collect()
}
fn place(a: &mut App, t: usize, bar: i32, clip: usize) {
    let tr = &a.s.p.tracks[t];
    let Some(bars) = (1..=a.pages.song.last_len.max(1)).rev().find(|n| free(tr, None, bar, *n)) else { return };
    a.s.edit_song("", |p| p.tracks[t].blocks.push(Block { bar, bars, clip }));
    a.s.slot[t] = clip;
}
fn choose(a: &mut App, t: usize, bar: i32) {
    let l = clips(a, t);
    if l.is_empty() {
        return a.s.say("Make a clip on this track first");
    }
    let b = at(a, t, bar);
    let tr = &a.s.p.tracks[t];
    let items = l.iter().map(|i| format!("Scene {}  ({} bars)", i + 1, tr.clips[*i].as_ref().map_or(0, |c| c.len / BAR))).collect();
    let now = b.as_ref().map_or(a.s.slot[t], |b| b.clip);
    let title = format!("{}: which clip?", tr.name);
    let now = l.iter().position(|i| *i == now);
    a.menu(title, items, now, move |a, k| match b {
        Some(b) => a.s.edit_song("", |p| p.tracks[t].blocks.iter_mut().filter(|x| x.bar == b.bar).for_each(|x| x.clip = l[k])),
        None => place(a, t, bar, l[k]),
    });
}
fn tap(a: &mut App, t: usize, bar: i32) {
    let l = clips(a, t);
    if l.len() == 1 && at(a, t, bar).is_none() { place(a, t, bar, l[0]) } else { choose(a, t, bar) }
}
fn remove(a: &mut App, t: usize, b: &Block) {
    let bar = b.bar;
    a.s.edit_song("", |p| p.tracks[t].blocks.retain(|b| b.bar != bar));
}
pub fn remove_at(a: &mut App, x: f32, y: f32) {
    if x < GX || y < GY {
        return;
    }
    let t = (((y - GY) / ROW) as usize).min(TRACKS - 1);
    if let Some(b) = at(a, t, a.pages.song.bar(x)) {
        remove(a, t, &b);
    }
}

struct Line(At);
impl Ctl for Line {
    fn at(&self) -> &At {
        &self.0
    }
    fn grid(&self) -> bool {
        true
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.0;
        let s = &a.pages.song;
        let (bw, view, bars, p) = (s.bw(), s.view, s.bars, &a.s.p);
        let px = |bar: f32| GX + (bar - view as f32) * bw;
        g.rbox(x, y, w, h, ink::WELL);
        for i in 0..=bars {
            let (q, lx) = (view + i, GX + i as f32 * bw);
            let big = q % 4 == 0;
            if big || bars <= 32 {
                g.line(lx, if big { y + 20.0 } else { GY }, lx, y + h, if big { rgb(0x3A3A3A) } else { rgb(0x232323) }, if big { 2.0 } else { 1.0 });
            }
            if i < bars && q % if bars > 32 { 8 } else { 4 } == 0 {
                g.text((q + 1).to_string(), lx + 6.0, y + 21.0, 19.0, ink::DIM);
            }
        }
        if p.looped {
            let (l, r) = (px(p.loop_a as f32).clamp(GX, END), px(p.loop_b as f32).clamp(GX, END));
            g.box_r(l, y + 34.0, r - l, 8.0, ink::YELLOW, 2.0);
        }
        for (t, tr) in p.tracks.iter().enumerate() {
            let (ty, c, sel) = (GY + t as f32 * ROW, a.color(t), a.s.track == t);
            g.rbox(x, ty + 2.0, GX - x - 4.0, ROW - 4.0, if sel { c } else { ink::PANEL });
            g.text(&tr.name, x + 10.0, ty + ROW / 2.0, 20.0, if sel { ink::DARK } else { ink::TEXT }).bold().max(GX - 24.0);
            g.line(GX, ty + ROW, END, ty + ROW, rgb(0x262626), 1.0);
            for b in &tr.blocks {
                let (l0, r0) = (px(b.bar as f32), px(b.end() as f32));
                if r0 < GX || l0 > END {
                    continue;
                }
                let (l, r) = (l0.max(GX), r0.min(END));
                g.rbox(l + 1.0, ty + 4.0, r - l - 2.0, ROW - 8.0, mix(c, ink::BG, 0.2));
                g.rbox(l + 1.0, ty + 4.0, r - l - 2.0, 24.0, c);
                g.text((b.clip + 1).to_string(), l + 9.0, ty + 17.0, 19.0, ink::DARK).bold().max((r - l - 10.0).max(1.0));
                let Some(cl) = &tr.clips[b.clip] else { continue };
                let Some((lo, hi)) = cl.range() else { continue };
                let hi = hi.max(lo + 8);
                let tick = bw / BAR as f32;
                for z in (0..b.bars * BAR).step_by(cl.len as usize) {
                    let zx = l0 + z as f32 * tick;
                    if zx >= END || zx + cl.len as f32 * tick <= GX {
                        continue;
                    }
                    for n in &cl.notes {
                        let nx = zx + n.start as f32 * tick;
                        if nx >= l && nx < r - 2.0 && n.start < cl.len && n.start + z < b.bars * BAR {
                            let ny = ty + 32.0 + (ROW - 46.0) * (hi - n.pitch) as f32 / (hi - lo) as f32;
                            g.flat(nx, ny, (n.len as f32 * tick - 0.5).min(r - nx - 2.0).max(1.5), 3.5, fade(rgb(0x101010), 0.75));
                        }
                    }
                }
            }
        }
        let end = p.song_bars();
        if (view..=view + bars).contains(&end) {
            g.line(px(end as f32), GY, px(end as f32), y + h, ink::RED, 2.0);
        }
        let st = px(a.s.song_start as f32);
        if (GX - 1.0..=END).contains(&st) {
            g.tri(st, y + 26.0, 9.0, 1, ink::GREEN);
        }
        if a.s.live.playing && p.song_mode {
            let hx = px(a.s.live.pos / BAR as f32);
            if (GX..=END).contains(&hx) {
                g.line(hx, y + 20.0, hx, y + h, ink::WHITE, 2.5);
            }
        }
        if a.show_focus() {
            let k = at(a, a.s.track, s.cur);
            let (l, n) = k.map_or((s.cur, 1), |b| (b.bar, b.bars));
            let l0 = px(l as f32).max(GX);
            g.frame(l0, GY + a.s.track as f32 * ROW + 2.0, (n as f32 * bw).min(END - l0), ROW - 4.0, if a.inside && focus { ink::GREEN } else { ink::WHITE }, 3.0, 4.0);
            if !a.inside {
                self.0.ring(g, a, focus, 6.0);
            }
        }
    }
    fn down(&self, a: &mut App, x: f32, y: f32, _: u64) {
        let s = &mut a.pages.song;
        s.moved = false;
        s.x0 = x;
        s.ruler = y < GY || x < GX;
        s.v0 = s.view;
        s.hold = None;
        if y >= GY {
            s.t = (((y - GY) / ROW) as usize).min(TRACKS - 1);
            let t = s.t;
            a.s.select(t);
        }
        if a.pages.song.ruler {
            return;
        }
        let s = &mut a.pages.song;
        s.from = s.bar(x);
        s.cur = s.from.max(0);
        let (t, from) = (s.t, s.from);
        if let Some(b) = at(a, t, from) {
            let s = &mut a.pages.song;
            let e = GX + (b.end() - s.view) as f32 * s.bw();
            s.edge = e - x < 34.0 && b.bars as f32 * s.bw() > 60.0;
            (s.hold, s.b0, s.n0) = (Some(b.bar), b.bar, b.bars);
        }
    }
    fn drag(&self, a: &mut App, x: f32, _: f32, _: u64) {
        let s = &mut a.pages.song;
        s.moved |= (x - s.x0).abs() > 14.0;
        if !s.moved {
            return;
        }
        let (t, d) = (s.t, s.bar(x) - s.from);
        let Some(hold) = s.hold.filter(|_| !s.ruler) else {
            s.view = (s.v0 - round((x - s.x0) / s.bw())).clamp(0, 512);
            return;
        };
        let (edge, b0, n0) = (s.edge, s.b0, s.n0);
        let Some(b) = at(a, t, hold) else { return };
        if edge {
            size(a, t, &b, n0 + d);
        } else {
            let bar = shift(a, t, &b, b0 + d - b.bar);
            a.pages.song.hold = Some(bar);
            a.pages.song.cur = bar;
        }
    }
    fn up(&self, a: &mut App, x: f32, y: f32, _: u64, inside: bool) {
        if a.pages.song.moved || !inside {
            return;
        }
        if y < GY {
            let bar = a.pages.song.bar(x).max(0);
            a.s.seek(bar);
            a.pages.song.cur = bar;
        } else if x >= GX {
            tap(a, a.pages.song.t, a.pages.song.cur);
        }
    }
    fn turn(&self, a: &mut App, d: f32) {
        let s = &mut a.pages.song;
        s.cur = (s.cur + s.acc.add(d * 0.5)).max(0);
        s.follow();
    }
    fn wheel(&self, a: &mut App, d: f32, sideways: f32) {
        let s = &mut a.pages.song;
        s.view = (s.view - s.acc.add((d + sideways) * s.bars as f32 / 16.0)).clamp(0, 512);
    }
    fn act(&self, a: &mut App, x: Act, down: bool) -> bool {
        let (t, cur) = (a.s.track, a.pages.song.cur);
        let k = at(a, t, cur);
        let s = &mut a.pages.song;
        if x == Act::Ok {
            if down {
                (s.held, s.used) = (true, false);
            } else if std::mem::take(&mut s.held) && !s.used {
                tap(a, t, cur);
            }
            return true;
        }
        if !down {
            return false;
        }
        match (x, k) {
            (Act::Left | Act::Right, k) => {
                let d = if x == Act::Right { 1 } else { -1 };
                match k {
                    Some(b) if s.held => {
                        s.used = true;
                        let to = shift(a, t, &b, d);
                        a.pages.song.cur += to - b.bar;
                    }
                    Some(b) if a.fine => size(a, t, &b, b.bars + d),
                    Some(b) => s.cur = if d > 0 { b.end() } else { (b.bar - 1).max(0) },
                    None => s.cur = (cur + d).max(0),
                }
                a.pages.song.follow();
            }
            (Act::Up, _) if t == 0 => {
                if let Some(c) = a.ctl("loop") {
                    a.focus_on(&c);
                }
            }
            (Act::Up, _) => a.s.select(t - 1),
            (Act::Down, _) => a.s.select((t + 1).min(TRACKS - 1)),
            (Act::Alt, Some(b)) => remove(a, t, &b),
            (Act::Alt, None) => {}
            _ => return false,
        }
        true
    }
    fn hints(&self, a: &App) -> String {
        if !a.inside {
            "A  edit the timeline"
        } else if at(a, a.s.track, a.pages.song.cur).is_some() {
            "A  change clip    hold A + L/R  move    Y + L/R  length    X  delete"
        } else {
            "A  place a clip    R-stick  scroll"
        }
        .into()
    }
}

pub(super) fn build(_: &mut App, o: &mut Out) {
    let mut x = 6.0;
    let mut next = |k: &str, w: f32| {
        x += w + 6.0;
        At::new(k, x - w - 6.0, 138.0, w, 54.0)
    };
    o.add(label(next("loop", 110.0), "Loop", |a| a.s.edit_song("", |p| p.looped = !p.looped)).on(ink::YELLOW, |a| a.s.p.looped));
    o.add(field(next("la", 150.0), "From", |a| (a.s.p.loop_a + 1).to_string(), |a, d| {
        a.s.edit_song("loop", |p| {
            p.loop_a = (p.loop_a + round(d)).clamp(0, 511);
            p.loop_b = p.loop_b.max(p.loop_a + 1);
        })
    }));
    o.add(field(next("lb", 150.0), "To", |a| a.s.p.loop_b.to_string(), |a, d| a.s.edit_song("loop", |p| p.loop_b = (p.loop_b + round(d)).clamp(p.loop_a + 1, 512))));
    o.add(field(next("zoom", 200.0), "Show", |a| format!("{} bars", a.pages.song.bars), |a, d| a.pages.song.bars = step_in(&ZOOM, a.pages.song.bars, d, 1)));
    o.add(label(next("here", 180.0), "Start here", |a| a.s.seek(a.pages.song.cur)));
    o.add(label(next("scene", 200.0), "Add scene...", |a| {
        let l: Vec<usize> = (0..SCENES).filter(|k| a.s.p.tracks.iter().any(|t| t.clips[*k].is_some())).collect();
        let items = l.iter().map(|k| format!("Scene {}  ({} clips)", k + 1, a.s.p.tracks.iter().filter(|t| t.clips[*k].is_some()).count())).collect();
        a.menu("Add which scene at the end?", items, None, move |a, i| {
            let (clip, bar, bars) = (l[i], a.s.p.song_bars(), a.pages.song.last_len.max(4));
            a.s.edit_song("", |p| p.tracks.iter_mut().filter(|t| t.clips[clip].is_some()).for_each(|t| t.blocks.push(Block { bar, bars, clip })));
        });
    }));
    o.add(label(next("clear", 236.0), "Clear song", |a| {
        a.ask("Remove every block from the timeline?", "Clear", |a| a.s.edit_song("", |p| p.tracks.iter_mut().for_each(|t| t.blocks.clear())));
    }));
    o.add(Line(At::new("line", 6.0, 200.0, 1268.0, 44.0 + ROW * 8.0 + 4.0)));
}
pub fn enter(a: &mut App) {
    if !a.s.p.song_mode {
        a.s.say("Turn CLIPS to SONG at the top to hear the timeline");
    }
}
