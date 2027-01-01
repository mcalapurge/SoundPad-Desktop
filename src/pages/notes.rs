//! FL-style piano roll on synth tracks, step grid on drum tracks.
use super::Out;
use crate::engine::{BAR, PADS, PPQ, SCENES, SLOTS, STEP, TRACKS, p};
use crate::gfx::*;
use crate::input::Act;
use crate::model::{Clip, Note};
use crate::params::{self, round};
use crate::rng::Random;
use crate::theory;
use crate::ui::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    None,
    Move,
    Length,
    Keys,
    Lane,
    Pan,
    Scroll,
    Erase,
    Paint,
}
pub struct State {
    snap: i32,
    erase: bool,
    /// 0 = single notes, otherwise a chord on each note.
    stamp: usize,
    suggest: bool,
    /// The automated value shown below the notes; None = velocity.
    lane: Option<usize>,
    pub cur: i32,
    pub pitch: i32,
    low: i32,
    view: i32,
    bars: i32,
    note_len: i32,
    first: usize,
    page: i32,
    rows_for: i32,
    rows: Rc<[i32]>,
    score_key: String,
    score: [f32; 128],
    best: Vec<i32>,
    shown: Option<(usize, usize)>,
    // the finger
    mode: Mode,
    ids: Vec<u32>,
    at0: (i32, i32),
    t0: i32,
    p0: usize,
    moved: bool,
    sx: f32,
    sy: f32,
    v0: i32,
    l0: usize,
    fingers: Vec<u64>,
    fresh: bool,
    add: bool,
    tap: Option<(u32, u64)>,
    // the button
    held: Vec<u32>,
    paint: bool,
    acc: Acc,
    acc2: Acc,
}
impl Default for State {
    fn default() -> Self {
        State {
            snap: STEP,
            erase: false,
            stamp: 0,
            suggest: false,
            lane: None,
            cur: 0,
            pitch: 69,
            low: 57,
            view: 0,
            bars: 2,
            note_len: STEP * 2,
            first: 0,
            page: 0,
            rows_for: -1,
            rows: Rc::new([]),
            score_key: String::new(),
            score: [0.0; 128],
            best: vec![],
            shown: None,
            mode: Mode::None,
            ids: vec![],
            at0: (0, 0),
            t0: 0,
            p0: 0,
            moved: false,
            sx: 0.0,
            sy: 0.0,
            v0: 0,
            l0: 0,
            fingers: vec![],
            fresh: false,
            add: false,
            tap: None,
            held: vec![],
            paint: false,
            acc: Acc::default(),
            acc2: Acc::default(),
        }
    }
}
const SN: [&str; 6] = ["1/4", "1/8", "1/16", "1/32", "1/8 T", "1/16 T"];
const SV: [i32; 6] = [PPQ, PPQ / 2, STEP, STEP / 2, 32, 16];
// the roll from GY to GB, the lane below it
const GX: f32 = 92.0;
const GY: f32 = 284.0;
const GB: f32 = 796.0;
const LH: f32 = 108.0;
const END: f32 = 1274.0;
const SEEN: usize = 16;
const ROW: f32 = (GB - GY) / SEEN as f32;

fn len(a: &App) -> i32 {
    a.s.clip().map_or(BAR * if a.s.t().drum() { 1 } else { 2 }, |c| c.len)
}
fn is_black(p: i32) -> bool {
    matches!(p % 12, 1 | 3 | 6 | 8 | 10)
}

// ---- rows: with scale lock only notes of the scale are shown, unless the clip already uses others ----
fn rows(a: &mut App) -> Rc<[i32]> {
    let (root, sc) = (a.s.p.root, a.s.p.sc());
    let fold = a.s.p.lock && a.s.clip().is_none_or(|c| c.notes.iter().all(|n| theory::in_scale(n.pitch, root, sc)));
    let k = if fold { root * 100 + a.s.p.scale as i32 } else { 9999 };
    let n = &mut a.pages.notes;
    if k != n.rows_for {
        n.rows_for = k;
        n.rows = (12..=119).filter(|p| !fold || theory::in_scale(*p, root, sc)).collect();
    }
    n.rows.clone()
}
fn row_of(r: &[i32], p: i32) -> usize {
    r.binary_search(&p).unwrap_or_else(|i| i).min(r.len() - 1)
}
/// What the roll shows right now.
struct Geo {
    r: Rc<[i32]>,
    base: usize,
    px: f32,
    view: i32,
}
fn geo(a: &mut App) -> Geo {
    let r = rows(a);
    let n = &a.pages.notes;
    Geo { base: row_of(&r, n.low).min(r.len().saturating_sub(SEEN)), r, px: (END - GX) / (n.bars * BAR) as f32, view: n.view }
}
impl Geo {
    fn y(&self, p: i32) -> f32 {
        GB - (row_of(&self.r, p) as f32 - self.base as f32 + 1.0) * ROW
    }
    fn x(&self, t: i32) -> f32 {
        GX + (t - self.view) as f32 * self.px
    }
    fn tick(&self, x: f32) -> i32 {
        self.view + ((x - GX) / self.px) as i32
    }
    fn row(&self, y: f32) -> usize {
        ((self.base as i32 + ((GB - y) / ROW).floor() as i32).max(0) as usize).min(self.r.len() - 1)
    }
    fn top(&self) -> usize {
        self.r.len().saturating_sub(SEEN)
    }
}
fn note_at(a: &App, t: i32, p: i32) -> Option<Note> {
    a.s.clip()?.notes.iter().rfind(|n| n.pitch == p && t >= n.start && t < n.end()).cloned()
}
fn here(a: &App) -> Option<Note> {
    note_at(a, a.pages.notes.cur, a.pages.notes.pitch)
}
fn follow(a: &mut App) {
    let g = geo(a);
    let n = &mut a.pages.notes;
    let r = row_of(&g.r, n.pitch);
    if r < g.base {
        n.low = g.r[r];
    } else if r >= g.base + SEEN {
        n.low = g.r[r + 1 - SEEN];
    }
    if n.cur < n.view {
        n.view = n.cur / BAR * BAR;
    }
    if n.cur >= n.view + n.bars * BAR {
        n.view = (n.cur / BAR - n.bars + 1) * BAR;
    }
    n.view = n.view.max(0);
}
/// Adds a note, or a chord on it, and returns what was added.
fn put(a: &mut App, t: i32, pitch: i32) -> Vec<Note> {
    let (stamp, l, vel) = (a.pages.notes.stamp, a.pages.notes.note_len, a.s.velocity());
    let pitches = if stamp == 0 { vec![pitch] } else { theory::stack_on(pitch, stamp - 1, a.s.p.root, a.s.p.sc()) };
    let new: Vec<Note> = pitches.iter().map(|p| Note::new(t, l, *p, vel)).collect();
    let add = new.clone();
    a.s.edit("", |c| {
        for x in add {
            c.notes.retain(|n| !(n.pitch == x.pitch && n.start < x.end() && n.end() > x.start && n.start >= x.start));
            c.notes.push(x);
        }
    });
    if !a.s.live.playing {
        a.s.blip(&pitches, 0.7, 220);
    }
    new
}
fn remove(a: &mut App, id: u32) {
    a.s.edit_old("", |c| c.notes.retain(|n| n.id != id));
}
pub fn remove_at(a: &mut App, x: f32, y: f32) {
    if a.s.t().drum() {
        if x > LX && y < GB {
            let st = step_at(a, x);
            let pad = a.pages.notes.first + (((y - TOP) / CH).max(0.0) as usize).min(7);
            set_step(a, st, pad, false);
        }
        return;
    }
    let g = geo(a);
    if x > GX && (GY..GB).contains(&y) {
        if let Some(n) = note_at(a, g.tick(x), g.r[g.row(y)]) {
            remove(a, n.id);
        }
    }
}

// ---- suggestions ----
/// Notes of other tracks, or of the chords on the IDEAS page, at a time of this clip.
fn around(a: &App, t: i32) -> Vec<i32> {
    let (s, p) = (&a.s, &a.s.p);
    let mut o = vec![];
    for (i, tr) in p.tracks.iter().enumerate() {
        if i == s.track || tr.drum() {
            continue;
        }
        let k = if s.live.playing { usize::try_from(s.live.slot[i]).ok() } else { Some(s.slot[s.track]) };
        let Some(c) = k.and_then(|k| tr.clips[k].as_ref()) else { continue };
        let q = t % c.len;
        o.extend(c.notes.iter().filter(|n| q >= n.start && q < n.end()).map(|n| n.pitch));
    }
    if o.is_empty() && !p.chords.is_empty() {
        o = theory::chord(p.chords[(t / BAR) as usize % p.chords.len()], p.root, p.sc(), 3);
    }
    o
}
fn scores(a: &mut App) {
    let (s, cur) = (&a.s, a.pages.notes.cur);
    let notes = s.clip().map(|c| c.notes.as_slice()).unwrap_or_default();
    let k = format!("{cur} {} {} {} {} {notes:?}", s.p.root, s.p.scale, s.track, s.slot[s.track]);
    if k == a.pages.notes.score_key {
        return;
    }
    let mut by_start = std::collections::BTreeMap::new();
    for n in notes.iter().filter(|n| n.start < cur) {
        let e = by_start.entry(n.start).or_insert(n.pitch);
        *e = n.pitch.max(*e);
    }
    let before: Vec<i32> = by_start.into_values().collect();
    let score = theory::suggest(&before, &around(a, cur), s.p.root, s.p.sc(), cur % PPQ == 0);
    let mut best: Vec<i32> = (0..128).collect();
    best.sort_by(|x, y| score[*y as usize].total_cmp(&score[*x as usize]));
    best.truncate(3);
    let n = &mut a.pages.notes;
    (n.score_key, n.score, n.best) = (k, score, best);
}
fn add_best(a: &mut App) {
    scores(a);
    let Some(&b) = a.pages.notes.best.first() else { return };
    a.pages.notes.pitch = b;
    put(a, a.pages.notes.cur, b);
    let l = len(a);
    let n = &mut a.pages.notes;
    n.cur += n.note_len;
    if n.cur >= l {
        n.cur = 0;
    }
    follow(a);
}

// ---- lane under the grid: velocity or one automated parameter ----
fn lane_ids(a: &App) -> Vec<usize> {
    let t = a.s.t();
    let mut l: Vec<usize> = a.s.clip().map(|c| c.lanes.keys().copied().collect()).unwrap_or_default();
    if t.drum() {
        l.extend([p::VOL, p::PAN, p::SEND_A, p::SEND_B]);
    } else {
        l.extend([p::CUT, p::RES, p::F_ENV, 2, 3, p::FM, p::HP_CUT, p::AMP_D, p::L1 + 3, p::VOL, p::PAN, p::SEND_A, p::SEND_B]);
    }
    for k in (0..SLOTS).filter(|k| t.v[p::fx(*k, 0)] > 0.0) {
        l.extend((0..8).map(|i| p::fx(k, 2 + i)).filter(|i| a.s.spec(a.s.track, *i).used()));
    }
    let mut seen = std::collections::HashSet::new();
    l.retain(|i| seen.insert(*i));
    l
}
fn lane_name(a: &App) -> String {
    a.pages.notes.lane.map_or("Velocity".into(), |l| params::title(a.s.track, l, &a.s.t().v))
}
fn draw_lane(g: &Gfx, a: &App, x0: f32, scale: f32, from: i32, span: i32, pad: Option<i32>) {
    let y = GB + 6.0;
    g.flat(x0, y, END - x0, LH, rgb(0x1D1D1D));
    g.text(lane_name(a), 12.0, y + 20.0, 17.0, ink::DIM).max(x0 - 14.0);
    let (c, b, hh) = (a.color(a.s.track), y + LH - 4.0, LH - 10.0);
    let x = |t: i32| x0 + (t - from) as f32 * scale;
    let Some(lane) = a.pages.notes.lane else {
        let notes = a.s.clip().map(|c| c.notes.as_slice()).unwrap_or_default();
        for n in notes.iter().filter(|n| n.start >= from && n.start < from + span && pad.is_none_or(|p| p == n.pitch)) {
            let v = hh * n.vel as f32 / 127.0;
            g.box_r(x(n.start) + 1.0, b - v, (STEP as f32 * scale * 0.5).clamp(6.0, 14.0), v, if n.start == a.pages.notes.cur && a.show_focus() { ink::WHITE } else { c }, 2.0);
        }
        return;
    };
    let l = a.s.clip().and_then(|c| c.lanes.get(&lane));
    let sp = a.s.spec(a.s.track, lane);
    let w = STEP as f32 * scale;
    for i in from / STEP..(from + span) / STEP {
        let (v, nx) = (l.and_then(|l| l.get(i as usize)).copied().unwrap_or(f32::NAN), x(i * STEP));
        if v.is_nan() {
            g.block(nx + w / 2.0, b - hh * sp.norm(a.s.get(a.s.track, lane)), 4.0, 4.0, ink::FAINT, 0.0);
        } else {
            let q = hh * sp.norm(v);
            g.flat(nx + 1.0, b - q, w - 2.0, q, fade(ink::RED, 0.35));
            g.flat(nx, b - q - 2.0, w, 4.0, ink::RED);
        }
    }
}
fn touch_lane(a: &mut App, t: i32, y: f32, pad: Option<i32>) {
    let v = ((GB + 6.0 + LH - 4.0 - y) / (LH - 10.0)).clamp(0.0, 1.0);
    if !(0..len(a)).contains(&t) {
        return;
    }
    if let Some(lane) = a.pages.notes.lane {
        let sp = a.s.spec(a.s.track, lane);
        return a.s.edit(&format!("lane{lane}"), |c| c.lane(lane)[(t / STEP) as usize] = sp.fit(sp.min + v * sp.span()));
    }
    let mine = |n: &&Note| pad.is_none_or(|p| p == n.pitch);
    let near = a.s.clip().and_then(|c| c.notes.iter().filter(mine).filter(|n| (n.start - t).abs() < STEP).min_by_key(|n| (n.start - t).abs()));
    let Some(st) = near.map(|n| n.start) else { return };
    a.s.edit_old("vel", |c| {
        for n in c.notes.iter_mut().filter(|n| n.start == st && pad.is_none_or(|p| p == n.pitch)) {
            n.vel = round(v * 127.0).clamp(1, 127);
        }
    });
}
/// The right stick on the lane at the cursor.
fn turn_lane(a: &mut App, lane: usize, q: i32) {
    let sp = a.s.spec(a.s.track, lane);
    let (now, i) = (a.s.get(a.s.track, lane), (a.pages.notes.cur / STEP) as usize);
    a.s.edit(&format!("lane{lane}"), |c| {
        let l = c.lane(lane);
        let i = i.min(l.len() - 1);
        let v = if l[i].is_nan() { now } else { l[i] };
        l[i] = sp.fit(v + q as f32 * if sp.whole { 1.0 } else { sp.span() / 60.0 });
    });
}

/// The piano roll.
struct Roll(At);
impl Ctl for Roll {
    fn at(&self) -> &At {
        &self.0
    }
    fn grid(&self) -> bool {
        true
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.0;
        if a.pages.notes.suggest {
            scores(a);
        }
        let m = geo(a);
        let (n, s) = (&a.pages.notes, &a.s);
        let (c, cl) = (a.color(s.track), s.clip());
        let heard = s.live.playing && s.live.slot[s.track] == s.slot[s.track] as i32;
        let head = s.live.clip_pos[s.track];
        g.flat(x, y, w, h, ink::WELL);
        for (i, &p) in m.r[m.base..].iter().take(SEEN).enumerate() {
            let ry = GB - (i + 1) as f32 * ROW;
            let (black, root) = (is_black(p), p % 12 == s.p.root);
            g.flat(GX, ry, END - GX, ROW - 1.0, if root { rgb(0x303438) } else if black { rgb(0x202020) } else { rgb(0x292929) });
            let down = heard && cl.is_some_and(|c| c.notes.iter().any(|n| n.pitch == p && (head as i32) >= n.start && (head as i32) < n.end()));
            g.box_r(x, ry, GX - x - 3.0, ROW - 1.0, if down { c } else if black { rgb(0x333333) } else { rgb(0xCFCFCF) }, 2.0);
            let t = g.text(theory::name(p), GX - 12.0, ry + ROW / 2.0, 18.0, if black && !down { ink::TEXT } else { ink::DARK }).right();
            drop(if root { t.bold() } else { t });
            let v = n.score[p as usize];
            if n.suggest && v > 0.55 {
                g.flat(GX, ry, END - GX, ROW - 1.0, fade(ink::GREEN, (v - 0.5) * 0.35));
                if let Some(k) = n.best.iter().position(|b| *b == p) {
                    g.dot(x + 14.0, ry + ROW / 2.0, 11.0, ink::GREEN);
                    g.text((k + 1).to_string(), x + 14.0, ry + ROW / 2.0, 16.0, ink::DARK).mid().bold();
                }
            }
        }
        if n.snap as f32 * m.px > 7.0 {
            for q in (n.view / n.snap * n.snap..=n.view + n.bars * BAR).step_by(n.snap as usize) {
                let col = if q % BAR == 0 { rgb(0x707070) } else if q % PPQ == 0 { rgb(0x454545) } else { rgb(0x1C1C1C) };
                g.line(m.x(q), GY, m.x(q), GB, col, if q % PPQ == 0 { 2.0 } else { 1.0 });
            }
        }
        for k in 0..n.bars * 4 {
            let t = n.view + k * PPQ;
            if k % 4 == 0 || n.bars <= 4 {
                let s = if k % 4 == 0 { format!("{}", t / BAR + 1) } else { format!("{}.{}", t / BAR + 1, k % 4 + 1) };
                g.text(s, m.x(t) + 6.0, y + 15.0, 17.0, ink::DIM);
            }
        }
        let q = g.clip(GX, GY, END - GX, GB - GY);
        // other tracks, faint
        for (i, t) in s.p.tracks.iter().enumerate().filter(|(i, t)| *i != s.track && !t.drum()) {
            let _ = i;
            for k in t.clips[s.slot[s.track]].iter().flat_map(|c| &c.notes).filter(|k| m.r.binary_search(&k.pitch).is_ok()) {
                q.box_r(m.x(k.start), m.y(k.pitch) + ROW * 0.35, k.len as f32 * m.px - 1.0, ROW * 0.3, fade(ink::WHITE, 0.22), 1.0);
            }
        }
        for k in cl.iter().flat_map(|c| &c.notes) {
            let (l, r, ny) = (m.x(k.start), m.x(k.end()), m.y(k.pitch));
            if r < GX || l > END {
                continue;
            }
            q.box_r(l + 1.0, ny + 1.0, r - l - 2.0, ROW - 3.0, mix(mix(c, ink::BG, 0.45), c, k.vel as f32 / 127.0), 3.0);
            q.box_r(r - q.dx(6.0), ny + 4.0, q.dx(3.0), ROW - 9.0, fade(rgb(0), 0.44), 1.0);
            if r - l > 52.0 {
                q.text(theory::name(k.pitch), l + 8.0, ny + ROW / 2.0, 17.0, ink::DARK).bold();
            }
        }
        let end = m.x(len(a));
        if end < END {
            q.flat(end, GY, END - end, GB - GY, fade(rgb(0x101010), 0.63));
        }
        if a.show_focus() {
            let on = here(a);
            let col = if focus && a.inside { ink::GREEN } else { ink::WHITE };
            q.flat(m.x(n.cur), GY, 2.0, GB - GY, fade(col, 0.35));
            let (st, l) = on.map_or((n.cur, n.snap), |k| (k.start, k.len));
            q.frame(m.x(st), m.y(n.pitch), l as f32 * m.px, ROW - 1.0, col, 3.0, 3.0);
        }
        if heard && !s.p.song_mode {
            let hx = GX + (head - n.view as f32) * m.px;
            q.line(hx, GY, hx, GB, ink::WHITE, 2.5);
        }
        draw_lane(g, a, GX, m.px, n.view, n.bars * BAR, None);
        if !a.inside {
            self.0.ring(g, a, focus, 6.0);
        }
    }
    fn down(&self, a: &mut App, x: f32, y: f32, id: u64) {
        let m = geo(a);
        let n = &mut a.pages.notes;
        if !n.fingers.contains(&id) {
            n.fingers.push(id);
        }
        let second = n.fingers.len() == 2;
        if n.fingers.len() > 2 {
            return;
        }
        (n.sx, n.sy, n.v0, n.l0) = (x, y, n.view, m.base);
        if second {
            // the first finger has just drawn a note, but this is a two-finger scroll
            let ids = std::mem::take(&mut n.ids);
            let undo = n.mode == Mode::Length && n.fresh;
            n.mode = Mode::Pan;
            if undo {
                a.s.edit_old("", |c| c.notes.retain(|n| !ids.contains(&n.id)));
            }
            return;
        }
        n.moved = false;
        n.fresh = false;
        n.ids.clear();
        if y > GB {
            n.mode = Mode::Lane;
            if x > GX {
                touch_lane(a, m.tick(x), y, None);
            }
            return;
        }
        if y < GY {
            return n.mode = Mode::Scroll;
        }
        let pitch = m.r[m.row(y)];
        if x < GX {
            n.mode = Mode::Keys;
            n.pitch = pitch;
            return a.s.blip(&[pitch], 0.7, 220);
        }
        let t = m.tick(x);
        if t >= len(a) {
            return a.pages.notes.mode = Mode::Scroll;
        }
        let k = note_at(a, t, pitch);
        let n = &mut a.pages.notes;
        n.pitch = pitch;
        n.cur = t / n.snap * n.snap;
        if n.erase {
            n.mode = Mode::Erase;
            if let Some(k) = k {
                a.s.edit_old("erase", |c| c.notes.retain(|n| n.id != k.id));
            }
            return;
        }
        match k {
            None => {
                let at = n.cur;
                let new = put(a, at, pitch);
                let n = &mut a.pages.notes;
                n.ids = new.iter().map(|n| n.id).collect();
                n.mode = Mode::Length;
                n.fresh = true;
            }
            Some(k) => {
                n.cur = k.start;
                n.ids = vec![k.id];
                n.at0 = (k.start, k.pitch);
                n.t0 = t;
                n.p0 = m.row(y);
                let edge = (m.x(k.end()) - x) * 1.0 < 24.0 && k.len as f32 * m.px > 44.0;
                n.mode = if edge { Mode::Length } else { Mode::Move };
                a.s.mark("");
            }
        }
    }
    fn drag(&self, a: &mut App, x: f32, y: f32, id: u64) {
        let m = geo(a);
        let l = len(a);
        let n = &mut a.pages.notes;
        n.moved |= (x - n.sx).abs() > 10.0 || (y - n.sy).abs() > 10.0;
        let low = |n: &State| m.r[(n.l0 as i32 + round((y - n.sy) / ROW)).clamp(0, m.top() as i32) as usize];
        let far = (l - BAR).max(0);
        match n.mode {
            Mode::Pan if n.fingers.last() == Some(&id) => {
                n.view = (round((n.v0 as f32 - (x - n.sx) / m.px) / n.snap as f32) * n.snap).clamp(0, far);
                n.low = low(n);
            }
            Mode::Lane if x > GX => touch_lane(a, m.tick(x), y, None),
            Mode::Keys if n.moved => n.low = low(n),
            Mode::Scroll => n.view = (round((n.v0 as f32 - (x - n.sx) / m.px) / BAR as f32) * BAR).clamp(0, far),
            Mode::Erase if x > GX && (GY..GB).contains(&y) => {
                if let Some(k) = note_at(a, m.tick(x), m.r[m.row(y)]) {
                    a.s.edit_old("erase", |c| c.notes.retain(|n| n.id != k.id));
                }
            }
            Mode::Length if n.moved => {
                let (ids, snap) = (n.ids.clone(), n.snap);
                let Some(c) = a.s.clip_mut() else { return };
                let Some(first) = ids.first().and_then(|i| c.note(*i)).map(|k| k.clone()) else { return };
                let want = (m.tick(x) - first.start).div_euclid(snap) * snap + snap;
                if want == first.len || want < snap {
                    return;
                }
                for k in c.notes.iter_mut().filter(|k| ids.contains(&k.id)) {
                    k.len = want.min(l - k.start).max(1);
                }
                a.pages.notes.note_len = want.min(l - first.start).max(1);
                a.s.push();
            }
            Mode::Move if n.moved => {
                let d = round((m.tick(x) - n.t0) as f32 / n.snap as f32) * n.snap;
                let st = (n.at0.0 + d).clamp(0, l - 1);
                let r = row_of(&m.r, n.at0.1) as i32 + m.row(y.clamp(GY, GB - 1.0)) as i32 - n.p0 as i32;
                let np = m.r[r.clamp(0, m.r.len() as i32 - 1) as usize];
                let Some(id) = n.ids.first().copied() else { return };
                let Some(k) = a.s.clip_mut().and_then(|c| c.note(id)) else { return };
                let up = k.pitch != np;
                if !up && k.start == st {
                    return;
                }
                (k.start, k.pitch) = (st, np);
                (a.pages.notes.cur, a.pages.notes.pitch) = (st, np);
                if up && !a.s.live.playing {
                    a.s.blip(&[np], 0.7, 220);
                }
                a.s.push();
            }
            _ => {}
        }
    }
    fn up(&self, a: &mut App, _: f32, _: f32, id: u64, _: bool) {
        let now = a.s.now();
        let n = &mut a.pages.notes;
        n.fingers.retain(|f| *f != id);
        let tapped = n.ids.first().copied().filter(|_| n.mode == Mode::Move && !n.moved);
        if n.fingers.is_empty() {
            n.mode = Mode::None;
        }
        let Some(id) = tapped else { return };
        // a second tap on the same note removes it
        if n.tap.take().is_some_and(|t| t.0 == id && now - t.1 < 400) {
            return remove(a, id);
        }
        n.tap = Some((id, now));
        let Some(k) = a.s.clip_mut().and_then(|c| c.note(id)).cloned() else { return };
        a.pages.notes.note_len = k.len;
        if !a.s.live.playing {
            a.s.blip(&[k.pitch], 0.7, 220);
        }
    }
    fn turn(&self, a: &mut App, d: f32) {
        let k = here(a);
        let q = a.pages.notes.acc.add(d * if k.is_some() { 2.0 } else { 0.35 });
        if q == 0 {
            return;
        }
        let (lane, stamp) = (a.pages.notes.lane, a.pages.notes.stamp);
        match (k, lane) {
            (_, Some(l)) => turn_lane(a, l, q),
            (Some(k), None) => {
                a.s.edit_old("vel", |c| {
                    for z in c.notes.iter_mut().filter(|z| z.start == k.start && (z.id == k.id || stamp > 0)) {
                        z.vel = (z.vel + q).clamp(1, 127);
                    }
                });
                a.s.say(format!("Velocity {}", (k.vel + q).clamp(1, 127)));
            }
            _ => {
                let r = rows(a);
                let n = &mut a.pages.notes;
                n.pitch = r[(row_of(&r, n.pitch) as i32 + q).clamp(0, r.len() as i32 - 1) as usize];
                follow(a);
            }
        }
    }
    fn wheel(&self, a: &mut App, d: f32, sideways: f32) {
        let (m, far) = (geo(a), (len(a) - BAR).max(0));
        let fine = a.fine;
        let n = &mut a.pages.notes;
        let (up, side) = if fine { (0.0, d + sideways) } else { (d, sideways) };
        n.low = m.r[(m.base as i32 + n.acc.add(up)).clamp(0, m.top() as i32) as usize];
        n.view = (n.view - n.acc2.add(side) * PPQ).clamp(0, far);
    }
    fn act(&self, a: &mut App, x: Act, down: bool) -> bool {
        let (cur, pitch, snap) = (a.pages.notes.cur, a.pages.notes.pitch, a.pages.notes.snap);
        if x == Act::Ok {
            if !down {
                a.pages.notes.held.clear();
                return true;
            }
            if a.fine {
                add_best(a);
                return true;
            }
            let (ids, l) = match here(a) {
                None => {
                    let new = put(a, cur, pitch);
                    (new.iter().map(|n| n.id).collect(), None)
                }
                Some(k) => {
                    a.s.mark("");
                    if !a.s.live.playing {
                        a.s.blip(&[k.pitch], 0.7, 220);
                    }
                    (vec![k.id], Some(k.len))
                }
            };
            let n = &mut a.pages.notes;
            n.held = ids;
            n.fresh = l.is_none();
            n.note_len = l.unwrap_or(n.note_len);
            return true;
        }
        if !down {
            return false;
        }
        let dx = (x == Act::Right) as i32 - (x == Act::Left) as i32;
        let dy = (x == Act::Up) as i32 - (x == Act::Down) as i32;
        if x == Act::Alt {
            if let Some(k) = here(a) {
                remove(a, k.id);
            }
            return true;
        }
        if dx == 0 && dy == 0 {
            return false;
        }
        let (r, l, fine) = (rows(a), len(a), a.fine);
        let up = |p: i32, d: i32| r[(row_of(&r, p) as i32 + d).clamp(0, r.len() as i32 - 1) as usize];
        if !a.pages.notes.held.is_empty() {
            let (held, fresh) = (a.pages.notes.held.clone(), a.pages.notes.fresh);
            let mut moved: Vec<Note> = vec![];
            let Some(c) = a.s.clip_mut() else { return true };
            for z in c.notes.iter_mut().filter(|z| held.contains(&z.id)) {
                if dx != 0 && (fresh || fine) {
                    z.len = (z.len + dx * snap).clamp(snap.min(l - z.start), l - z.start);
                } else {
                    z.start = (z.start + dx * snap).clamp(0, l - snap);
                    z.pitch = up(z.pitch, dy);
                }
                moved.push(z.clone());
            }
            if let Some(z) = moved.iter().find(|z| z.id == held[0]) {
                let n = &mut a.pages.notes;
                (n.cur, n.pitch) = (z.start, z.pitch);
                if dx != 0 && (fresh || fine) {
                    n.note_len = z.len;
                }
            }
            if dy != 0 && !a.s.live.playing {
                a.s.blip(&moved.iter().map(|z| z.pitch).collect::<Vec<_>>(), 0.7, 220);
            }
            a.s.push();
            follow(a);
            return true;
        }
        if fine {
            match here(a) {
                Some(k) if dx != 0 => {
                    let n = (k.len + dx * snap).clamp(snap.min(l - k.start), l - k.start);
                    a.s.edit_old("len", |c| _ = c.note(k.id).map(|z| z.len = n));
                    a.pages.notes.note_len = n;
                }
                _ if dy != 0 => a.pages.notes.pitch = r[row_of(&r, (pitch + dy * 12).clamp(12, 119))],
                _ => a.pages.notes.cur = (cur + dx * BAR).clamp(0, l - snap),
            }
        } else {
            a.pages.notes.cur = (cur / snap * snap + dx * snap).rem_euclid(l);
            a.pages.notes.pitch = up(pitch, dy);
        }
        follow(a);
        true
    }
    fn hints(&self, a: &App) -> String {
        if !a.inside {
            "A  edit notes"
        } else if here(a).is_some() {
            "hold A + D-pad  move    Y + L/R  length    R-stick  velocity    X  delete"
        } else {
            "A  add, hold + L/R  length    Y + A  suggested note    Y + D-pad  jump"
        }
        .into()
    }
}

// ---- the drum grid: a row per pad, a button per 16th ----
const LX: f32 = 196.0;
const CW: f32 = (END - LX) / 16.0;
const TOP: f32 = 262.0;
const CH: f32 = (GB - TOP) / 8.0;

fn at_step(a: &App, st: i32, pad: usize) -> Option<&Note> {
    a.s.clip()?.notes.iter().find(|n| n.pitch == pad as i32 && n.start / STEP == st)
}
fn step_at(a: &App, x: f32) -> i32 {
    a.pages.notes.page * 16 + (((x - LX) / CW) as i32).clamp(0, 15)
}
fn set_step(a: &mut App, st: i32, pad: usize, on: bool) {
    if st * STEP >= len(a) || at_step(a, st, pad).is_some() == on {
        return;
    }
    let (p, vel) = (pad as i32, a.s.velocity());
    if on {
        a.s.edit("step", |c| c.notes.push(Note::new(st * STEP, STEP / 2, p, vel)));
        if !a.s.live.playing {
            a.s.blip(&[p], 0.7, 220);
        }
    } else {
        a.s.edit("step", |c| c.notes.retain(|n| n.pitch != p || n.start / STEP != st));
    }
}
struct Steps(At);
impl Steps {
    fn lane(&self, a: &mut App, x: f32, y: f32) {
        if x > LX {
            let st = step_at(a, x);
            a.pages.notes.cur = st * STEP;
            touch_lane(a, st * STEP, y, Some(a.s.pad as i32));
        }
    }
}
impl Ctl for Steps {
    fn at(&self) -> &At {
        &self.0
    }
    fn grid(&self) -> bool {
        true
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.0;
        g.flat(x, y, w, h, ink::WELL);
        let (s, n) = (&a.s, &a.pages.notes);
        let (c, l) = (a.color(s.track), len(a));
        let heard = s.live.playing && s.live.slot[s.track] == s.slot[s.track] as i32 && !s.p.song_mode;
        let head = if heard { (s.live.clip_pos[s.track] / STEP as f32) as i32 } else { -1 };
        for r in 0..8 {
            let (pad, ry) = (n.first + r, TOP + r as f32 * CH);
            let sel = s.pad == pad;
            let bw = LX - x - 8.0;
            g.rbox(x + 2.0, ry + 2.0, bw, CH - 4.0, if sel { c } else { ink::PANEL });
            g.rbox(x + 2.0, ry + 2.0, bw, CH - 4.0, fade(ink::WHITE, s.live.flash[pad] * 0.6));
            g.text((pad + 1).to_string(), x + 12.0, ry + CH / 2.0, 18.0, if sel { ink::DARK } else { ink::DIM });
            g.text(pad_name(a, pad), x + 42.0, ry + CH / 2.0, 21.0, if sel { ink::DARK } else { ink::TEXT }).bold().max(LX - x - 56.0);
            for i in 0..16 {
                let (st, sx) = (n.page * 16 + i, LX + i as f32 * CW);
                let k = at_step(a, st, pad);
                let cell = |col| g.box_r(sx + 3.0, ry + 3.0, CW - 6.0, CH - 6.0, col, 5.0);
                cell(if st * STEP >= l { rgb(0x191919) } else if i / 4 % 2 == 0 { rgb(0x3B3B3B) } else { rgb(0x2C2C2C) });
                if let Some(k) = k {
                    cell(mix(mix(c, ink::BG, 0.55), c, k.vel as f32 / 127.0));
                }
                if st == head {
                    cell(fade(ink::WHITE, if k.is_some() { 0.69 } else { 0.19 }));
                }
                if sel && st == n.cur / STEP && a.show_focus() {
                    g.frame(sx + 1.0, ry + 1.0, CW - 2.0, CH - 2.0, if focus && a.inside { ink::GREEN } else { ink::WHITE }, 3.0, 6.0);
                }
            }
        }
        draw_lane(g, a, LX, CW / STEP as f32, n.page * BAR, BAR, Some(s.pad as i32));
        if !a.inside {
            self.0.ring(g, a, focus, 6.0);
        }
    }
    fn down(&self, a: &mut App, x: f32, y: f32, id: u64) {
        let n = &mut a.pages.notes;
        (n.sy, n.l0) = (y, n.first);
        if y > GB {
            n.mode = Mode::Lane;
            return self.lane(a, x, y);
        }
        let pad = n.first + (((y - TOP) / CH).max(0.0) as usize).min(7);
        a.s.pad = pad;
        if x < LX {
            n.mode = Mode::Keys;
            return a.s.pad_down(id, pad, None);
        }
        n.mode = Mode::Paint;
        let st = step_at(a, x);
        let add = at_step(a, st, pad).is_none();
        a.pages.notes.cur = (st * STEP).min(len(a) - STEP);
        a.pages.notes.add = add;
        set_step(a, st, pad, add);
    }
    fn drag(&self, a: &mut App, x: f32, y: f32, id: u64) {
        let n = &mut a.pages.notes;
        match n.mode {
            Mode::Lane => self.lane(a, x, y),
            Mode::Keys => {
                let to = (n.l0 as i32 + round((n.sy - y) / CH)).clamp(0, 8) as usize;
                if to != n.first {
                    n.first = to;
                    a.s.pad_up(id);
                }
            }
            Mode::Paint if x > LX && y < GB => {
                let (st, add) = (step_at(a, x), n_add(a));
                if st * STEP < len(a) {
                    a.pages.notes.cur = st * STEP;
                    set_step(a, st, a.s.pad, add);
                }
            }
            _ => {}
        }
    }
    fn up(&self, a: &mut App, _: f32, _: f32, id: u64, _: bool) {
        a.s.pad_up(id);
        a.pages.notes.mode = Mode::None;
    }
    fn turn(&self, a: &mut App, d: f32) {
        let q = a.pages.notes.acc.add(d * 2.0);
        if q == 0 {
            return;
        }
        if let Some(l) = a.pages.notes.lane {
            return turn_lane(a, l, q);
        }
        let Some(k) = at_step(a, a.pages.notes.cur / STEP, a.s.pad).cloned() else { return };
        let v = (k.vel + q).clamp(1, 127);
        a.s.edit_old("vel", |c| _ = c.note(k.id).map(|z| z.vel = v));
        a.s.say(format!("Velocity {v}"));
    }
    fn wheel(&self, a: &mut App, d: f32, _: f32) {
        let n = &mut a.pages.notes;
        n.first = (n.first as i32 - n.acc.add(d)).clamp(0, 8) as usize;
    }
    fn act(&self, a: &mut App, x: Act, down: bool) -> bool {
        let (st, pad) = (a.pages.notes.cur / STEP, a.s.pad);
        match x {
            Act::Ok => {
                a.pages.notes.paint = down;
                if down {
                    let add = at_step(a, st, pad).is_none();
                    a.pages.notes.add = add;
                    set_step(a, st, pad, add);
                }
            }
            _ if !down => return false,
            Act::Left | Act::Right => {
                let d = if x == Act::Right { 1 } else { -1 } * if a.fine { 4 } else { 1 };
                let to = (st + d).rem_euclid(len(a) / STEP);
                let n = &mut a.pages.notes;
                (n.cur, n.page) = (to * STEP, to / 16);
                if n.paint {
                    let add = n.add;
                    set_step(a, to, pad, add);
                }
            }
            Act::Up | Act::Down => {
                a.s.pad = (pad + if x == Act::Down { 1 } else { PADS - 1 }) % PADS;
                let n = &mut a.pages.notes;
                n.first = n.first.clamp(a.s.pad.saturating_sub(7), a.s.pad.min(8));
            }
            Act::Alt => set_step(a, st, pad, false),
            _ => return false,
        }
        true
    }
    fn hints(&self, a: &App) -> String {
        if a.inside { "A  step on / off, hold + L/R  paint    Y + L/R  jump a beat    R-stick  velocity    X  clear" } else { "A  edit steps" }.into()
    }
}
fn n_add(a: &App) -> bool {
    a.pages.notes.add
}

pub(super) fn build(a: &mut App, o: &mut Out) {
    let (drum, l) = (a.s.t().drum(), len(a));
    let lane_gone = a.pages.notes.lane.is_some_and(|i| !a.s.spec(a.s.track, i).used());
    let n = &mut a.pages.notes;
    n.cur = n.cur.clamp(0, l - 1);
    n.page = n.page.clamp(0, (l / BAR - 1).max(0));
    if n.view >= l {
        n.view = 0;
    }
    if drum {
        n.cur = n.cur / STEP * STEP;
    }
    if lane_gone {
        n.lane = None;
    }
    let w = 1268.0 / 8.0;
    let mut i = 0;
    let mut slot = |k: &str| {
        i += 1;
        At::new(k, 6.0 + (i - 1) as f32 * w, 198.0, w - 6.0, 52.0)
    };
    fn go(a: &mut App, k: usize) {
        a.s.slot[a.s.track] = k;
        if a.s.live.playing && !a.s.p.song_mode && a.s.clip().is_some() {
            a.s.launch(a.s.track, Some(k));
        }
        a.relayout();
    }
    o.add(
        field(slot("clip"), "Clip", |a| (a.s.slot[a.s.track] + 1).to_string(), |a, d| {
            a.s.slot[a.s.track] = (a.s.slot[a.s.track] as i32 + round(d)).clamp(0, SCENES as i32 - 1) as usize;
            a.relayout();
        })
        .open(|a| {
            let items = a.s.t().clips.iter().enumerate().map(|(k, c)| format!("Scene {}{}", k + 1, if c.is_none() { "  (empty)" } else { "" })).collect();
            let now = a.s.slot[a.s.track];
            a.menu("Which clip?", items, Some(now), go);
        }),
    );
    o.add(field(slot("len"), "Bars", |a| (len(a) / BAR).to_string(), |a, d| {
        a.s.edit("len", |c| c.resize((c.len / BAR + round(d)).clamp(1, 16) * BAR));
        a.relayout();
    }));
    if drum {
        o.add(field(slot("page"), "Bar", |a| format!("{} / {}", a.pages.notes.page + 1, len(a) / BAR), |a, d| {
            let max = len(a) / BAR - 1;
            let n = &mut a.pages.notes;
            n.page = (n.page + round(d)).clamp(0, max.max(0));
            n.cur = n.page * BAR;
        }));
        o.add(label(slot("fill"), "Fill row", |a| {
            let (p, vel) = (a.s.pad as i32, a.s.velocity());
            a.choose(format!("{}: fill the row", p + 1), &["Every beat", "Every 1/8", "Every 1/16", "Off-beats", "Beats 2 and 4", "Clear row"], None, move |a, k| {
                let (every, off) = [(4, 0), (2, 0), (1, 0), (4, 2), (8, 4), (1000, 1000)][k];
                a.s.edit("", |c| {
                    c.notes.retain(|n| n.pitch != p);
                    let steps = (off..c.steps()).step_by(every).map(|st| Note::new(st as i32 * STEP, STEP / 2, p, vel));
                    c.notes.extend(steps);
                });
            });
        }));
        o.add(field(slot("vel"), "Vel", |a| a.s.velocity().to_string(), |a, d| a.s.set_velocity(a.s.velocity() + round(d) * 5)));
        o.add(label(slot("erase"), "Groove...", |a| a.goto("IDEAS")));
    } else {
        let si = |a: &App| SV.iter().position(|s| *s == a.pages.notes.snap).unwrap_or(2);
        o.add(
            field(slot("snap"), "Snap", move |a| SN[si(a)].into(), move |a, d| a.pages.notes.snap = SV[(si(a) as i32 + round(d)).clamp(0, 5) as usize])
                .open(move |a| a.choose("Snap to", &SN, Some(si(a)), |a, i| a.pages.notes.snap = SV[i])),
        );
        o.add(field(slot("zoom"), "Show", |a| a.pages.notes.bars.to_string(), |a, d| {
            a.pages.notes.bars = step_in(&[1, 2, 4, 8], a.pages.notes.bars, d, 1);
            follow(a);
        }));
        let stamps = || [&["Note"][..], &theory::CHORDS].concat();
        o.add(
            field(slot("stamp"), "", move |a| if a.pages.notes.stamp == 0 { "Single notes".into() } else { format!("+ {}", stamps()[a.pages.notes.stamp]) }, |a, d| {
                a.pages.notes.stamp = (a.pages.notes.stamp as i32 + round(d)).rem_euclid(9) as usize;
            })
            .open(move |a| a.choose("Each note adds a", &stamps(), Some(a.pages.notes.stamp), |a, i| a.pages.notes.stamp = i)),
        );
        o.add(
            label(slot("suggest"), "Suggest", |a| {
                a.pages.notes.suggest ^= true;
                if a.pages.notes.suggest {
                    a.s.say("Green rows fit best. Y + A adds the best one, or use Tools");
                }
            })
            .on(ink::GREEN, |a| a.pages.notes.suggest)
            .hint("A  show which notes fit at the cursor"),
        );
    }
    o.add(
        field(slot("lane"), "", lane_name, |a, d| {
            let l: Vec<Option<usize>> = std::iter::once(None).chain(lane_ids(a).into_iter().map(Some)).collect();
            let i = l.iter().position(|x| *x == a.pages.notes.lane).unwrap_or(0) as i32;
            a.pages.notes.lane = l[(i + round(d)).rem_euclid(l.len() as i32) as usize];
        })
        .open(|a| {
            let l = lane_ids(a);
            let used = |i: &usize| a.s.clip().is_some_and(|c| c.lanes.contains_key(i));
            let items = std::iter::once("Velocity".to_string()).chain(l.iter().map(|i| format!("{}{}", if used(i) { "* " } else { "" }, params::title(a.s.track, *i, &a.s.t().v)))).collect();
            let now = a.pages.notes.lane.map_or(Some(0), |x| l.iter().position(|i| *i == x).map(|i| i + 1));
            a.menu("Show below the notes", items, now, move |a, k| a.pages.notes.lane = k.checked_sub(1).map(|k| l[k]));
        }),
    );
    o.add(button(slot("tools"), |a| if a.pages.notes.erase { "ERASING" } else { "Tools..." }.into(), tools).on(ink::RED, |a| a.pages.notes.erase));
    let at = At::new("roll", 6.0, 256.0, 1268.0, 656.0);
    if drum { o.add(Steps(at)) } else { o.add(Roll(at)) }
}
fn tools(a: &mut App) {
    let erase = if a.pages.notes.erase { "Draw with touch" } else { "Erase with touch" };
    let names = [
        "Add suggested note", erase, "Quantise", "Humanise", "Octave up", "Octave down", "Scale step up", "Scale step down", "Legato", "Reverse", "Double length", "Half speed", "Double speed",
        "Clear automation", "Clear notes",
    ];
    a.choose("Tools", &names, None, |a, k| {
        let drum = a.s.t().drum();
        match k {
            0 if !drum => {
                a.pages.notes.suggest = true;
                return add_best(a);
            }
            0 => return,
            1 => return a.pages.notes.erase ^= true,
            _ if a.s.clip().is_none() => return,
            _ => {}
        }
        let (snap, root, sc) = (a.pages.notes.snap, a.s.p.root, a.s.p.sc());
        a.s.edit_old("", |c| tool(c, k, drum, snap, |p, d| theory::step(p, d, root, sc)));
        if !drum && (k == 4 || k == 5) {
            a.pages.notes.pitch = (a.pages.notes.pitch + if k == 4 { 12 } else { -12 }).clamp(12, 119);
            follow(a);
        }
        if k >= 13 {
            a.s.say("Cleared (Undo brings it back)");
        }
        a.relayout();
    });
}
fn tool(c: &mut Clip, k: usize, drum: bool, snap: i32, step: impl Fn(i32, i32) -> i32) {
    let l = c.len;
    let mut r = Random::fresh();
    let starts: Vec<i32> = c.notes.iter().map(|n| n.start).collect();
    for n in &mut c.notes {
        match k {
            2 => n.start = (n.start + snap / 2) / snap * snap % l,
            3 => {
                n.vel = (n.vel + r.range(-14, 15)).clamp(1, 127);
                n.start = (n.start + r.range(-2, 4)).clamp(0, l - 1);
            }
            4 | 5 if !drum => n.pitch = (n.pitch + if k == 4 { 12 } else { -12 }).clamp(0, 127),
            6 | 7 if !drum => n.pitch = step(n.pitch, if k == 6 { 1 } else { -1 }),
            8 => n.len = (starts.iter().filter(|s| **s > n.start).min().copied().unwrap_or(l) - n.start).max(1),
            9 => n.start = (l - n.start - if drum { STEP } else { n.len }).clamp(0, l - 1),
            11 if l <= BAR * 8 => {
                n.start *= 2;
                n.len *= 2;
            }
            12 => {
                n.start /= 2;
                n.len = (n.len / 2).max(1);
            }
            _ => {}
        }
    }
    match k {
        10 if l <= BAR * 8 => c.double(),
        11 if l <= BAR * 8 => c.resize(l * 2),
        12 if l > BAR => c.resize(l / 2),
        12 => {
            let more: Vec<Note> = c.notes.iter().map(|n| n.at(n.start + l / 2)).collect();
            c.notes.extend(more);
        }
        13 => c.lanes.clear(),
        14 => c.notes.clear(),
        _ => {}
    }
}
/// When another clip comes up, its notes are brought into view.
pub fn back(a: &mut App) {
    let now = (a.s.track, a.s.slot[a.s.track]);
    if a.pages.notes.shown == Some(now) {
        return;
    }
    let drum = a.s.t().drum();
    let r = rows(a);
    let first = a.s.clip().and_then(|c| Some((c.range()?, c.notes.iter().min_by_key(|n| n.start)?.pitch)));
    let start = (a.s.t().octave + 1) * 12 + a.s.p.root;
    let n = &mut a.pages.notes;
    n.shown = Some(now);
    (n.view, n.cur, n.page) = (0, 0, 0);
    n.fingers.clear();
    n.held.clear();
    if drum {
        return;
    }
    match first {
        Some(((lo, hi), pitch)) => {
            n.low = r[row_of(&r, (lo + hi) / 2).saturating_sub(SEEN / 2).min(r.len().saturating_sub(SEEN))];
            n.pitch = r[row_of(&r, pitch)];
        }
        None => (n.pitch, n.low) = (start, start),
    }
}
const _: () = assert!(TRACKS == 8);
