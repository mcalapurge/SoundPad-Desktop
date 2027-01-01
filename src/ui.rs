//! The screen: controls, the top bar, menus, and how buttons, fingers, mouse and keys reach them.
use crate::engine::{BAR, BUSES, MASTER, PPQ, RET_A, RET_B, STEP, TRACKS, p};
use crate::gfx::*;
use crate::input::{Act, Ev, Input};
use crate::pages::{self, PAGES};
use crate::params::round;
use crate::studio::Studio;
use eframe::egui::{self, Color32, Key};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// The name and place of a control.
#[derive(Clone)]
pub struct At {
    pub key: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl At {
    pub fn new(key: impl Into<String>, x: f32, y: f32, w: f32, h: f32) -> At {
        At { key: key.into(), x, y, w, h }
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// The edge that shows where the buttons are.
    pub fn ring(&self, g: &Gfx, a: &App, focus: bool, rad: f32) {
        if focus && a.show_focus() {
            let (c, t) = if a.editing { (ink::GREEN, 4.0) } else { (ink::ORANGE, 3.0) };
            g.frame(self.x - 2.0, self.y - 2.0, self.w + 4.0, self.h + 4.0, c, t, rad);
        }
    }
}

/// Something on the page that can be reached with the D-pad and touched.
pub trait Ctl {
    fn at(&self) -> &At;
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool);
    /// The right stick, the wheel and A + left/right change it.
    fn turns(&self) -> bool {
        false
    }
    /// A goes inside and the D-pad then belongs to it.
    fn grid(&self) -> bool {
        false
    }
    /// A short press of A opens a list or flips a switch instead of starting to edit.
    fn opens(&self, _: &App) -> bool {
        false
    }
    fn press(&self, _: &mut App) {}
    /// `d` counts coarse steps and can be a fraction.
    fn turn(&self, _: &mut App, _d: f32) {}
    fn wheel(&self, a: &mut App, d: f32, _sideways: f32) {
        if self.turns() {
            self.turn(a, d);
        }
    }
    fn alt(&self, _: &mut App) {}
    fn down(&self, _: &mut App, _x: f32, _y: f32, _id: u64) {}
    fn drag(&self, _: &mut App, _x: f32, _y: f32, _id: u64) {}
    fn up(&self, a: &mut App, _x: f32, _y: f32, _id: u64, inside: bool) {
        if inside {
            self.press(a);
        }
    }
    /// Buttons while inside a grid; true when used.
    fn act(&self, _: &mut App, _: Act, _down: bool) -> bool {
        false
    }
    fn hints(&self, _: &App) -> String {
        if self.turns() { "A  edit    R-stick  turn    X  reset" } else { "A  select" }.into()
    }
}
pub type C = Rc<dyn Ctl>;

type Do = Box<dyn Fn(&mut App)>;
type Say = Box<dyn Fn(&App) -> String>;
type Is = Box<dyn Fn(&App) -> bool>;

pub struct Button {
    at: At,
    text: Say,
    on: Is,
    color: Color32,
    size: f32,
    go: Do,
    alt: Option<Do>,
    hint: &'static str,
    icon: Option<Box<dyn Fn(&Gfx, &App, &At)>>,
    hold: Option<fn(&mut App, bool)>,
}
pub fn button(at: At, text: impl Fn(&App) -> String + 'static, go: impl Fn(&mut App) + 'static) -> Button {
    Button { at, text: Box::new(text), on: Box::new(|_| false), color: ink::ORANGE, size: 22.0, go: Box::new(go), alt: None, hint: "A  select", icon: None, hold: None }
}
/// A button whose text never changes.
pub fn label(at: At, text: &str, go: impl Fn(&mut App) + 'static) -> Button {
    let t = text.to_string();
    button(at, move |_| t.clone(), go)
}
impl Button {
    /// Lit in a colour while this is true.
    pub fn on(mut self, c: Color32, f: impl Fn(&App) -> bool + 'static) -> Self {
        self.on = Box::new(f);
        self.color = c;
        self
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    pub fn alt(mut self, f: impl Fn(&mut App) + 'static) -> Self {
        self.alt = Some(Box::new(f));
        self
    }
    pub fn hint(mut self, s: &'static str) -> Self {
        self.hint = s;
        self
    }
    pub fn icon(mut self, f: impl Fn(&Gfx, &App, &At) + 'static) -> Self {
        self.icon = Some(Box::new(f));
        self
    }
    /// By finger or mouse it works only as long as it is held.
    pub fn hold(mut self, f: fn(&mut App, bool)) -> Self {
        self.hold = Some(f);
        self
    }
}
impl Ctl for Button {
    fn at(&self) -> &At {
        &self.at
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let (t, on) = (&self.at, (self.on)(a));
        g.rbox(t.x, t.y, t.w, t.h, if on { self.color } else if a.touching(&t.key) { ink::LINE } else if a.hover(t) { rgb(0x414141) } else { ink::RAISED });
        g.text((self.text)(a), t.cx(), t.cy(), self.size, if on { ink::DARK } else { ink::TEXT }).mid().bold().max(t.w - 10.0);
        if let Some(i) = &self.icon {
            i(g, a, t);
        }
        t.ring(g, a, focus, 6.0);
    }
    fn press(&self, a: &mut App) {
        (self.go)(a)
    }
    fn alt(&self, a: &mut App) {
        if let Some(f) = &self.alt {
            f(a)
        }
    }
    fn down(&self, a: &mut App, _: f32, _: f32, _: u64) {
        if let Some(f) = self.hold {
            f(a, true)
        }
    }
    fn up(&self, a: &mut App, _: f32, _: f32, _: u64, inside: bool) {
        match self.hold {
            Some(f) => f(a, false),
            None if inside => self.press(a),
            _ => {}
        }
    }
    fn hints(&self, _: &App) -> String {
        self.hint.into()
    }
}

/// Collects small movements until they make a whole step.
#[derive(Default)]
pub struct Acc(Cell<f32>);
impl Acc {
    pub fn add(&self, d: f32) -> i32 {
        let v = self.0.get() + d;
        let n = v.trunc();
        self.0.set(v - n);
        n as i32
    }
    pub fn clear(&self) {
        self.0.set(0.0);
    }
}

/// A value of the project. Draws as a knob, a drop-down, a switch or a fader, depending on what it is.
pub struct Param {
    at: At,
    b: usize,
    id: usize,
    label: Option<&'static str>,
    color: Color32,
    fader: bool,
    acc: Acc,
    last: Cell<(f32, f32)>,
    moved: Cell<f32>,
}
pub fn param(b: usize, id: usize, x: f32, y: f32, w: f32, h: f32) -> Param {
    Param { at: At::new(format!("p{b}.{id}"), x, y, w, h), b, id, label: None, color: ink::BLUE, fader: false, acc: Acc::default(), last: Cell::default(), moved: Cell::default() }
}
impl Param {
    pub fn named(mut self, n: impl Into<Option<&'static str>>) -> Self {
        self.label = n.into();
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = c;
        self
    }
    pub fn fader(mut self) -> Self {
        self.fader = true;
        self
    }
    fn add(&self, a: &mut App, d: f32) {
        a.s.set(self.b, self.id, a.s.get(self.b, self.id) + d);
    }
    fn names(&self, a: &App) -> usize {
        a.s.spec(self.b, self.id).names.map_or(0, |n| n.len())
    }
    fn draw_fader(&self, g: &Gfx, a: &App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let v = a.s.shown(self.b, self.id);
        let (hh, fx) = (h - 62.0, x + w * 0.32);
        let yo = |v: f32| y + 20.0 + hh * (1.0 - v);
        g.block(fx, y + 20.0 + hh / 2.0, 6.0, hh, ink::WELL, 2.0);
        for d in [6.0f32, 0.0, -6.0, -12.0, -24.0, -40.0] {
            let q = yo((10f32.powf(d / 20.0) / 2.0).powf(1.0 / 3.0));
            g.line(fx - g.dx(16.0), q, fx - g.dx(8.0), q, if d == 0.0 { ink::TEXT } else { ink::FAINT }, 2.0);
        }
        for k in 0..2 {
            let m = a.s.live.peak[self.b][k];
            let mx = x + w * 0.62 + g.dx(k as f32 * 16.0);
            let bw = g.dx(13.0);
            g.box_r(mx, y + 20.0, bw, hh, ink::WELL, 2.0);
            let (n, hot) = (level(m) * hh, hh * level(0.5));
            let base = y + 20.0 + hh;
            g.box_r(mx, base - n.min(hot), bw, n.min(hot), ink::GREEN, 1.0);
            if n > hot {
                g.box_r(mx, base - n, bw, n - hot, if m > 0.97 { ink::RED } else { ink::YELLOW }, 1.0);
            }
        }
        g.block(fx, yo(v), 48.0, 30.0, if focus || a.touching(&self.at.key) { rgb(0xEDEDED) } else { rgb(0xB4B4B4) }, 4.0);
        g.block(fx, yo(v), 48.0, 3.0, ink::DARK, 0.0);
        g.text(a.s.spec(self.b, self.id).text(v), self.at.cx(), y + h - 20.0, 19.0, if focus { ink::ORANGE } else { ink::TEXT }).mid().max(w);
    }
}
impl Ctl for Param {
    fn at(&self) -> &At {
        &self.at
    }
    fn turns(&self) -> bool {
        true
    }
    fn opens(&self, a: &App) -> bool {
        self.names(a) > 0
    }
    fn turn(&self, a: &mut App, d: f32) {
        let sp = a.s.spec(self.b, self.id);
        if sp.whole {
            let n = self.acc.add(d * if d.abs() >= 1.0 { 1.0 } else { 0.3 });
            if n != 0 {
                self.add(a, n as f32);
            }
        } else {
            self.add(a, d * sp.span() / if a.fine { 400.0 } else { 50.0 });
        }
    }
    fn alt(&self, a: &mut App) {
        a.s.reset(self.b, self.id);
    }
    fn press(&self, a: &mut App) {
        let (b, id) = (self.b, self.id);
        let sp = a.s.spec(b, id);
        match sp.names {
            Some(n) if n.len() == 2 => a.s.flip(b, id),
            Some(n) => {
                let now = round(a.s.get(b, id)) as usize;
                a.menu(self.label.unwrap_or(sp.name), n.iter().map(|n| n.to_string()).collect(), Some(now), move |a, i| a.s.set(b, id, i as f32));
            }
            None => {}
        }
    }
    fn down(&self, _: &mut App, x: f32, y: f32, _: u64) {
        self.last.set((x, y));
        self.moved.set(0.0);
        self.acc.clear();
    }
    fn drag(&self, a: &mut App, x: f32, y: f32, _: u64) {
        let (lx, ly) = self.last.replace((x, y));
        self.moved.set(self.moved.get() + (ly - y).abs() + (x - lx).abs());
        if self.fader {
            return self.add(a, (ly - y) / (self.at.h - 62.0) / if a.fine { 6.0 } else { 1.0 });
        }
        if self.moved.get() < 8.0 || self.names(a) == 2 {
            return;
        }
        let d = (ly - y) + (x - lx) * 0.6;
        let sp = a.s.spec(self.b, self.id);
        if sp.whole {
            let n = self.acc.add(d / (260.0 / sp.span()).max(14.0));
            if n != 0 {
                self.add(a, n as f32);
            }
        } else {
            self.add(a, d * sp.span() / if a.fine { 1800.0 } else { 320.0 });
        }
    }
    fn up(&self, a: &mut App, _: f32, y: f32, _: u64, inside: bool) {
        if self.moved.get() >= 8.0 || !inside {
            return;
        }
        if self.opens(a) {
            self.press(a);
        } else if a.double(&self.at.key, y) {
            a.s.reset(self.b, self.id);
        }
    }
    fn hints(&self, a: &App) -> String {
        if self.opens(a) { "A  choose    R-stick  change    X  reset" } else { "A + L/R or R-stick  turn    Y  fine    X  reset" }.into()
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        if self.fader {
            self.draw_fader(g, a, focus);
            return self.at.ring(g, a, focus, 6.0);
        }
        let At { x, y, w, h, .. } = self.at;
        let cx = self.at.cx();
        let sp = a.s.spec(self.b, self.id);
        let (v, auto) = (a.s.shown(self.b, self.id), a.s.automated(self.b, self.id));
        let name = self.label.unwrap_or(sp.name);
        let hot = (focus && a.show_focus()) || a.touching(&self.at.key) || a.hover(&self.at);
        let title = |y: f32, col| _ = g.text(name, cx, y, 20.0, col).mid().max(w);
        match sp.names.map(|n| n.len()) {
            Some(n) => {
                title(y + 16.0, ink::DIM);
                let bh = (h - 34.0).min(if n == 2 { 44.0 } else { 48.0 });
                let by = y + 30.0 + (h - 34.0 - bh) / 2.0;
                if n == 2 {
                    let on = v > 0.5;
                    g.rbox(x + 6.0, by, w - 12.0, bh, if on { ink::ORANGE } else { ink::WELL });
                    g.text(sp.text(v.clamp(0.0, 1.0)), cx, by + bh / 2.0, 21.0, if on { ink::DARK } else { ink::DIM }).mid().bold();
                } else {
                    g.well(x + 4.0, by, w - 8.0, bh);
                    g.text(sp.text(v), x + 14.0, by + bh / 2.0, 21.0, ink::TEXT).bold().max(w - 18.0 - g.dx(28.0));
                    g.tri(x + w - 4.0 - g.dx(16.0), by + bh / 2.0, 7.0, 1, ink::DIM);
                }
            }
            None => {
                title(y + 15.0, if hot { ink::TEXT } else { ink::DIM });
                let r = (w * g.v.kx * 0.3).min((h - 58.0) / 2.0).min(36.0);
                let ky = y + 32.0 + r;
                let n = sp.norm(v).clamp(0.0, 1.0);
                let col = if auto { ink::RED } else { self.color };
                g.arc(cx, ky, r, 135.0, 270.0, rgb(0x0E0E0E), 7.0);
                let z = if sp.min < 0.0 { sp.norm(0.0) } else { 0.0 };
                if (n - z).abs() > 0.002 {
                    g.arc(cx, ky, r, 135.0 + 270.0 * z.min(n), 270.0 * (n - z).abs(), col, 7.0);
                }
                g.spoke(cx, ky, 135.0 + 270.0 * n, r * 0.25, r - 1.0, ink::TEXT, 4.0);
                if auto {
                    g.dot(cx + g.dx(r * 0.75 + 8.0), y + 36.0, 5.0, ink::RED);
                }
                g.text(sp.text(v), cx, ky + r + 15.0, 20.0, if hot { ink::ORANGE } else { ink::TEXT }).mid().max(w + 6.0);
            }
        }
        self.at.ring(g, a, focus, 6.0);
    }
}

/// A number or choice that is not part of a track, such as the tempo.
pub struct Field {
    at: At,
    label: &'static str,
    text: Say,
    open: Option<Do>,
    reset: Option<Do>,
    change: Box<dyn Fn(&mut App, f32)>,
    acc: Acc,
    slow: Acc,
    last: Cell<f32>,
    moved: Cell<f32>,
}
pub fn field(at: At, label: &'static str, text: impl Fn(&App) -> String + 'static, change: impl Fn(&mut App, f32) + 'static) -> Field {
    Field { at, label, text: Box::new(text), open: None, reset: None, change: Box::new(change), acc: Acc::default(), slow: Acc::default(), last: Cell::default(), moved: Cell::default() }
}
impl Field {
    pub fn open(mut self, f: impl Fn(&mut App) + 'static) -> Self {
        self.open = Some(Box::new(f));
        self
    }
    pub fn reset(mut self, f: impl Fn(&mut App) + 'static) -> Self {
        self.reset = Some(Box::new(f));
        self
    }
}
impl Ctl for Field {
    fn at(&self) -> &At {
        &self.at
    }
    fn turns(&self) -> bool {
        true
    }
    fn opens(&self, _: &App) -> bool {
        self.open.is_some()
    }
    fn turn(&self, a: &mut App, d: f32) {
        if d.abs() >= 1.0 {
            return (self.change)(a, if a.fine { d * 0.1 } else { d });
        }
        let n = self.slow.add(d * 0.35);
        if n != 0 {
            (self.change)(a, n as f32);
        }
    }
    fn press(&self, a: &mut App) {
        if let Some(f) = &self.open {
            f(a)
        }
    }
    fn alt(&self, a: &mut App) {
        if let Some(f) = &self.reset {
            f(a)
        }
    }
    fn down(&self, _: &mut App, x: f32, y: f32, _: u64) {
        self.last.set(y - x * 0.6);
        self.acc.clear();
        self.moved.set(0.0);
    }
    fn drag(&self, a: &mut App, x: f32, y: f32, _: u64) {
        let k = y - x * 0.6;
        let d = self.last.replace(k) - k;
        self.moved.set(self.moved.get() + d.abs());
        let n = self.acc.add(d / 16.0);
        if self.moved.get() >= 10.0 && n != 0 {
            (self.change)(a, n as f32);
        }
    }
    fn up(&self, a: &mut App, _: f32, _: f32, _: u64, inside: bool) {
        if self.moved.get() < 10.0 && inside {
            self.press(a);
        }
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let (cy, t) = (self.at.cy(), (self.text)(a));
        g.well(x, y, w, h);
        let arrow = if self.open.is_some() { g.dx(28.0) } else { 0.0 };
        if self.label.is_empty() {
            g.text(t, self.at.cx() - arrow / 3.5, cy, 22.0, ink::TEXT).mid().bold().max(w - 10.0 - arrow);
        } else {
            g.text(self.label, x + 10.0, cy, 19.0, ink::DIM);
            g.text(t, x + w - 10.0 - arrow * 0.72, cy, 22.0, ink::TEXT).right().bold().max(w - 26.0 - arrow * 0.72 - g.width(self.label, 19.0, false));
        }
        if self.open.is_some() {
            g.tri(x + w - g.dx(15.0), cy, 6.0, 1, ink::DIM);
        }
        self.at.ring(g, a, focus, 6.0);
    }
}

/// Meter height 0..1 for a peak.
pub fn level(x: f32) -> f32 {
    if x < 0.001 { 0.0 } else { ((20.0 * x.log10() + 54.0) / 54.0).clamp(0.0, 1.0) }
}

type Pick = Box<dyn FnOnce(&mut App, usize)>;
/// A list to choose from; entries run down each column.
pub struct Menu {
    title: String,
    pub items: Vec<String>,
    pub sel: usize,
    current: Option<usize>,
    pick: Pick,
    cols: usize,
    rows: usize,
    seen: usize,
    top: usize,
    at: At,
    cw: f32,
}
const RH: f32 = 60.0;
impl Menu {
    fn show(&mut self) {
        let r = self.sel % self.rows;
        self.top = self.top.clamp((r + 1).saturating_sub(self.seen), r).min(self.rows - self.seen);
    }
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (r, c) = ((y - self.at.y - 64.0) / RH, (x - self.at.x - 16.0) / self.cw);
        if r < 0.0 || c < 0.0 || r as usize >= self.seen || c as usize >= self.cols {
            return None;
        }
        Some(c as usize * self.rows + r as usize + self.top).filter(|k| *k < self.items.len())
    }
}
/// A question that is answered with a text, by keyboard or with the keys on the screen.
pub struct Typing {
    title: String,
    pub text: String,
    all: bool,
    done: Option<Box<dyn FnOnce(&mut App, String)>>,
    row: usize,
    col: usize,
    shift: bool,
}
const ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl-", "zxcvbnm_ <"];
const LAST: [&str; 4] = ["Shift", "Clear", "Cancel", "OK"];
fn key_at(row: usize, col: usize) -> At {
    if row < 4 { At::new("", 250.0 + col as f32 * 78.0, 420.0 + row as f32 * 66.0, 74.0, 62.0) } else { At::new("", 250.0 + col as f32 * 195.0, 690.0, 191.0, 62.0) }
}

pub struct App {
    pub s: Studio,
    pub input: Input,
    pub pages: pages::State,
    pub at: usize,
    pub ctls: Vec<C>,
    bar: Vec<C>,
    /// The chosen control of each page.
    pub focus: [String; PAGES],
    bar_focus: String,
    pub play_mode: bool,
    pub fine: bool,
    pub editing: bool,
    pub inside: bool,
    pub menu: Option<Menu>,
    pub typing: Option<Typing>,
    version: u32,
    touch: HashMap<u64, C>,
    ok_used: bool,
    ok_held: bool,
    last: u64,
    menu_touch: Option<(f32, usize, bool)>,
    tap: (String, u64, f32),
    mouse: Option<(f32, f32)>,
    /// The last input came from a gamepad or keys, so the focus edge is shown.
    pub keys: bool,
    fingers: bool,
    pub quit: bool,
    pub full: Option<bool>,
    /// Answers the next file question instead of a dialog; used by tests.
    pub answer: RefCell<Option<PathBuf>>,
    /// Whether folders may be shown in the system's file manager.
    pub reveal: bool,
    /// See [`crate::files::gaming_mode`].
    pub gaming: bool,
    front: bool,
    shift: bool,
}

impl App {
    pub fn new(s: Studio) -> App {
        let input = Input::new(&s.prefs);
        let mut a = App {
            s,
            input,
            pages: pages::State::default(),
            at: 0,
            ctls: vec![],
            bar: bar(),
            focus: Default::default(),
            bar_focus: String::new(),
            play_mode: false,
            fine: false,
            editing: false,
            inside: false,
            menu: None,
            typing: None,
            version: u32::MAX,
            touch: HashMap::new(),
            ok_used: false,
            ok_held: false,
            last: 0,
            menu_touch: None,
            tap: Default::default(),
            mouse: None,
            keys: false,
            fingers: false,
            quit: false,
            full: None,
            answer: RefCell::default(),
            reveal: true,
            gaming: crate::files::gaming_mode(),
            front: true,
            shift: false,
        };
        a.focus[0] = "c0.0".into();
        a.relayout();
        a
    }
    pub fn relayout(&mut self) {
        self.version = self.s.version;
        self.ctls = pages::build(self);
        if !self.ctls.iter().any(|c| c.at().key == self.focus[self.at]) {
            self.focus[self.at] = self.ctls.first().map(|c| c.at().key.clone()).unwrap_or_default();
        }
    }
    fn fresh(&mut self) {
        if self.version != self.s.version {
            self.relayout();
        }
    }
    pub fn touching(&self, key: &str) -> bool {
        self.touch.values().any(|c| c.at().key == key)
    }
    pub fn hover(&self, t: &At) -> bool {
        self.menu.is_none() && self.typing.is_none() && self.touch.is_empty() && self.mouse.is_some_and(|m| t.has(m.0, m.1))
    }
    /// With fingers or a mouse the edge around the chosen control would only distract.
    pub fn show_focus(&self) -> bool {
        self.keys || self.editing
    }
    /// True for the second of two quick taps on the same control.
    pub fn double(&mut self, key: &str, y: f32) -> bool {
        let now = self.s.now();
        let yes = self.tap.0 == key && now - self.tap.1 < 320 && (y - self.tap.2).abs() < 40.0;
        self.tap = if yes { Default::default() } else { (key.into(), now, y) };
        yes
    }
    pub fn ctl(&self, key: &str) -> Option<C> {
        self.ctls.iter().find(|c| c.at().key == key).cloned()
    }
    pub fn focused(&self) -> Option<C> {
        if self.bar_focus.is_empty() { self.ctl(&self.focus[self.at]) } else { self.bar.iter().find(|c| c.at().key == self.bar_focus).cloned() }
    }
    pub fn focus_on(&mut self, c: &C) {
        let key = c.at().key.clone();
        if self.bar.iter().any(|b| Rc::ptr_eq(b, c)) {
            self.bar_focus = key;
        } else {
            self.bar_focus.clear();
            self.focus[self.at] = key;
        }
        self.editing = false;
        if !c.grid() {
            self.inside = false;
        }
    }
    pub fn goto(&mut self, name: &str) {
        if let Some(i) = pages::NAMES.iter().position(|n| *n == name) {
            self.open(i);
        }
    }
    pub fn open(&mut self, i: usize) {
        let i = i % PAGES;
        if i == self.at {
            return;
        }
        pages::leave(self);
        self.s.hush();
        self.at = i;
        self.bar_focus.clear();
        self.editing = false;
        self.inside = false;
        if self.tracks() == 1 && self.s.bus >= TRACKS {
            self.s.select(self.s.track);
        }
        pages::enter(self);
        self.relayout();
        self.inside = self.focused().is_some_and(|c| c.grid());
    }
    /// 0 = no track row, 1 = the eight tracks, 2 = tracks, returns and master.
    fn tracks(&self) -> u8 {
        pages::TRACK_ROW[self.at]
    }
    pub fn pick_bus(&mut self, b: usize) {
        self.s.all_up();
        self.s.select(b);
        self.relayout();
        if !self.focused().is_some_and(|c| c.grid()) {
            self.inside = false;
        }
    }
    fn let_go(&mut self) {
        let mut out = vec![];
        self.input.clear(&mut out);
        out.into_iter().for_each(|e| self.event(e));
        self.fine = false;
        self.ok_held = false;
    }
    pub fn toggle_play_mode(&mut self) {
        self.let_go();
        self.s.all_up();
        self.play_mode = !self.play_mode;
        let what = if self.s.t().drum() { "pads" } else { "notes" };
        self.s.say(if self.play_mode { format!("Play mode: buttons play {what}") } else { "Buttons move around again".into() });
    }

    // ---- menus and questions ----
    pub fn menu(&mut self, title: impl Into<String>, items: Vec<String>, current: Option<usize>, pick: impl FnOnce(&mut App, usize) + 'static) {
        if items.is_empty() {
            return;
        }
        let n = items.len();
        let cols = 1 + (n > 7) as usize + (n > 16) as usize;
        let rows = n.div_ceil(cols);
        let seen = rows.min(11);
        let cw = if cols == 1 { 440.0 } else { 340.0 };
        let (w, h) = (cols as f32 * cw + 32.0, seen as f32 * RH + 88.0);
        let at = At::new("", (W - w) / 2.0, (H - h) / 2.0, w, h);
        let current = current.filter(|c| *c < n);
        let mut m = Menu { title: title.into(), items, sel: current.unwrap_or(0), current, pick: Box::new(pick), cols, rows, seen, top: 0, at, cw };
        m.show();
        self.menu = Some(m);
        self.touch.clear();
        self.menu_touch = None;
        self.editing = false;
    }
    /// Menu of fixed words.
    pub fn choose(&mut self, title: impl Into<String>, items: &[&str], current: Option<usize>, pick: impl FnOnce(&mut App, usize) + 'static) {
        self.menu(title, items.iter().map(|s| s.to_string()).collect(), current, pick);
    }
    pub fn ask(&mut self, q: impl Into<String>, yes: &str, f: impl FnOnce(&mut App) + 'static) {
        self.choose(q, &["Cancel", yes], None, |a, i| {
            if i == 1 {
                f(a)
            }
        });
    }
    pub fn ask_text(&mut self, title: &str, text: &str, done: impl FnOnce(&mut App, String) + 'static) {
        self.let_go();
        self.typing = Some(Typing { title: title.into(), text: text.into(), all: true, done: Some(Box::new(done)), row: 4, col: 3, shift: text.is_empty() });
    }
    fn picked(&mut self, k: usize) {
        if let Some(m) = self.menu.take() {
            (m.pick)(self, k);
            self.relayout();
        }
    }
    /// What a key of the on-screen keyboard does.
    fn type_key(&mut self, row: usize, col: usize) {
        let Some(t) = &mut self.typing else { return };
        if row < 4 {
            let c = ROWS[row].chars().nth(col).unwrap_or(' ');
            if c == '<' {
                return self.type_back();
            }
            let c = if t.shift { c.to_ascii_uppercase() } else { c };
            return self.type_text(&c.to_string());
        }
        match col {
            0 => t.shift = !t.shift,
            1 => t.text.clear(),
            2 => self.typing = None,
            _ => self.type_done(),
        }
    }
    fn type_back(&mut self) {
        if let Some(t) = &mut self.typing {
            if std::mem::take(&mut t.all) { t.text.clear() } else { _ = t.text.pop() }
        }
    }
    fn type_text(&mut self, s: &str) {
        let Some(t) = &mut self.typing else { return };
        if std::mem::take(&mut t.all) {
            t.text.clear();
        }
        t.shift = false;
        t.text.extend(s.chars().filter(|c| !c.is_control()));
        t.text = t.text.chars().take(32).collect();
    }
    fn type_done(&mut self) {
        let Some(mut t) = self.typing.take() else { return };
        let s = t.text.trim().to_string();
        if let Some(f) = t.done.take()
            && !s.is_empty()
        {
            f(self, s);
            self.relayout();
        }
    }
    /// Asks for a file to open. Filters are a name and endings.
    pub fn file_to_open(&mut self, title: &str, what: &str, ends: &[&str]) -> Option<PathBuf> {
        if self.gaming {
            self.s.say("Files are opened in Desktop Mode");
            return None;
        }
        self.answer.take().or_else(|| rfd::FileDialog::new().set_title(title).add_filter(what, ends).pick_file())
    }
    pub fn file_to_save(&mut self, title: &str, name: &str, what: &str, ends: &[&str]) -> Option<PathBuf> {
        if self.gaming {
            let dir = self.s.paths.music.clone();
            return match std::fs::create_dir_all(&dir) {
                Ok(()) => Some(crate::files::unused(&dir, name)),
                Err(e) => {
                    self.s.say(format!("Could not save to {}: {e}", dir.display()));
                    None
                }
            };
        }
        self.answer.take().or_else(|| rfd::FileDialog::new().set_title(title).set_file_name(name).add_filter(what, ends).save_file())
    }

    // ---- drawing ----
    pub fn color(&self, b: usize) -> Color32 {
        if b < TRACKS { ink::TRACK[self.s.p.tracks[b].color % 16] } else if b == MASTER { ink::ORANGE } else { rgb(0x9AA5B0) }
    }
    fn bus_count(&self) -> usize {
        if self.tracks() == 2 { BUSES } else { TRACKS }
    }
    pub fn draw(&mut self, g: &Gfx) {
        self.fresh();
        g.flat(0.0, 0.0, W, H, ink::BG);
        pages::back(self, g);
        self.fresh();
        let f = if self.bar_focus.is_empty() { self.focus[self.at].clone() } else { String::new() };
        let all = self.ctls.clone();
        for c in all.iter().filter(|c| c.at().key != f) {
            c.draw(g, self, false);
        }
        if let Some(c) = all.iter().find(|c| c.at().key == f) {
            c.draw(g, self, true);
        }
        pages::over(self);
        self.draw_bar(g);
        self.draw_hints(g);
        self.draw_menu(g);
        self.draw_typing(g);
    }
    fn draw_bar(&mut self, g: &Gfx) {
        g.flat(0.0, 0.0, W, 68.0, rgb(0x232323));
        for c in self.bar.clone() {
            let on = self.bar_focus == c.at().key;
            c.draw(g, self, on);
        }
        let l = &self.s.live;
        let t = l.pos.floor() as i32;
        let b = t.div_euclid(BAR);
        g.rbox(636.0, 8.0, 204.0, 52.0, ink::WELL);
        let (s, c) = if b < 0 { ("-1".into(), ink::RED) } else { ((b + 1).to_string(), ink::TEXT) };
        g.text(s, 708.0, 34.0, 27.0, c).right().bold();
        g.text(format!(".  {}  .  {}", t.rem_euclid(BAR) / PPQ + 1, t.rem_euclid(PPQ) / STEP + 1), 714.0, 34.0, 27.0, ink::TEXT).bold();
        g.text("CPU", 1182.0, 22.0, 16.0, ink::DIM);
        g.text(format!("{}%", round(l.load * 100.0)), 1272.0, 22.0, 18.0, if l.load > 0.8 { ink::RED } else { ink::TEXT }).right();
        let m = l.top(MASTER);
        g.box_r(1182.0, 40.0, 90.0, 12.0, ink::WELL, 2.0);
        g.box_r(1182.0, 40.0, 90.0 * level(m), 12.0, if m > 0.97 { ink::RED } else { ink::GREEN }, 2.0);

        let w = W / PAGES as f32;
        g.flat(0.0, 68.0, W, 62.0, rgb(0x1F1F1F));
        for (i, n) in pages::NAMES.iter().enumerate() {
            let (x, on) = (i as f32 * w, i == self.at);
            if on {
                g.flat(x, 68.0, w, 62.0, ink::BG);
                g.flat(x, 68.0, w, 4.0, ink::ORANGE);
            }
            g.text(n, x + w / 2.0, 100.0, 21.0, if on { ink::TEXT } else { ink::DIM }).mid().bold();
        }
        if self.tracks() == 0 {
            return;
        }
        let n = self.bus_count();
        let tw = W / n as f32;
        for i in 0..n {
            let (b, x) = (nth_bus(i), i as f32 * tw + 3.0);
            let (c, on) = (self.color(b), self.s.bus == b);
            g.rbox(x, 134.0, tw - 6.0, 54.0, if on { c } else { ink::PANEL });
            if !on {
                g.box_r(x, 134.0, g.dx(6.0), 54.0, c, 2.0);
            }
            g.text(self.s.p.bus_name(b), x + 14.0, 161.0, 20.0, if on { ink::DARK } else { ink::TEXT }).bold().max(tw - 34.0);
            g.box_r(x + 12.0, 181.0, (tw - 30.0) * level(l.top(b)), 4.0, if on { ink::DARK } else { c }, 1.0);
        }
    }
    fn draw_hints(&mut self, g: &Gfx) {
        g.flat(0.0, 918.0, W, 42.0, rgb(0x232323));
        let (m, c) = if let Some(b) = &self.s.busy {
            let p = *b.part.lock().unwrap_or_else(|e| e.into_inner());
            (format!("Exporting {}%   (SETUP > Cancel)", round(p * 100.0)), ink::BLUE)
        } else if self.s.showing() {
            (self.s.message.clone(), ink::ORANGE)
        } else if self.menu.is_some() || self.typing.is_some() {
            ("D-pad  move    A  choose    B  close".into(), ink::DIM)
        } else if self.play_mode {
            let k = if self.input.pad { "D-pad, A B X Y, LB RB LT RT  play    L3 R3  octave    sticks  knobs    VIEW  leave" } else { "Z X C V / A S D F / Q W E R / 1 2 3 4  play    - =  octave    Tab  leave" };
            (format!("PLAY MODE    {k}"), ink::YELLOW)
        } else if self.editing {
            ("LEFT / RIGHT  change    Y  fine    A or B  done".into(), ink::GREEN)
        } else if !self.keys {
            ("Drag or wheel  turn    Double click  reset    Right click  delete / reset    Space  play    Tab  play mode".into(), ink::DIM)
        } else {
            let h = self.focused().map(|c| c.hints(self)).unwrap_or_default();
            (h + if self.inside { "    B  leave" } else { "    LB RB  page    LT RT  track    VIEW  play mode" }, ink::DIM)
        };
        g.text(m, 16.0, 939.0, 20.0, c).max(1250.0);
    }
    fn draw_menu(&mut self, g: &Gfx) {
        let Some(m) = &self.menu else { return };
        let t = &m.at;
        g.flat(0.0, 0.0, W, H, fade(Color32::BLACK, 0.69));
        g.box_r(t.x, t.y, t.w, t.h, rgb(0x303030), 10.0);
        g.frame(t.x, t.y, t.w, t.h, ink::LINE, 2.0, 10.0);
        g.text(&m.title, t.x + 24.0, t.y + 34.0, 25.0, ink::TEXT).bold().max(t.w - 48.0);
        let over = self.mouse.filter(|_| !self.keys).and_then(|p| m.hit(p.0, p.1));
        for (i, s) in m.items.iter().enumerate() {
            let r = i % m.rows;
            if r < m.top || r >= m.top + m.seen {
                continue;
            }
            let (x, y) = (t.x + 16.0 + (i / m.rows) as f32 * m.cw, t.y + 64.0 + (r - m.top) as f32 * RH);
            let on = if self.keys { i == m.sel } else { over == Some(i) };
            g.rbox(x + 3.0, y + 3.0, m.cw - 6.0, RH - 6.0, if on { ink::ORANGE } else { ink::RAISED });
            if m.current == Some(i) {
                g.dot(x + 20.0, y + RH / 2.0, 6.0, if on { ink::DARK } else { ink::ORANGE });
            }
            g.text(s, x + 36.0, y + RH / 2.0, 23.0, if on { ink::DARK } else { ink::TEXT }).bold().max(m.cw - 54.0);
        }
        if m.rows > m.seen {
            let th = m.seen as f32 * RH;
            g.box_r(t.x + t.w - 10.0, t.y + 64.0 + th * m.top as f32 / m.rows as f32, 5.0, th * m.seen as f32 / m.rows as f32, ink::DIM, 2.0);
        }
    }
    fn draw_typing(&mut self, g: &Gfx) {
        let Some(t) = &self.typing else { return };
        g.flat(0.0, 0.0, W, H, fade(Color32::BLACK, 0.69));
        g.box_r(226.0, 250.0, 828.0, 526.0, rgb(0x303030), 10.0);
        g.frame(226.0, 250.0, 828.0, 526.0, ink::LINE, 2.0, 10.0);
        g.text(&t.title, 250.0, 286.0, 25.0, ink::TEXT).bold().max(780.0);
        g.well(250.0, 316.0, 776.0, 68.0);
        let w = g.width(&t.text, 30.0, false).min(740.0);
        if t.all && !t.text.is_empty() {
            g.rbox(262.0, 328.0, w + 8.0, 44.0, fade(ink::ORANGE, 0.45));
        }
        g.text(&t.text, 266.0, 350.0, 30.0, ink::TEXT).max(744.0);
        if self.s.now() / 500 % 2 == 0 {
            g.line(268.0 + w, 332.0, 268.0 + w, 368.0, ink::ORANGE, 2.0);
        }
        for row in 0..5 {
            for col in 0..if row < 4 { 10 } else { 4 } {
                let k = key_at(row, col);
                let c = if row < 4 { ROWS[row][col..=col].to_string() } else { LAST[col].into() };
                let c = match c.as_str() {
                    " " => "space".into(),
                    "<" => "del".into(),
                    _ if t.shift && row < 4 => c.to_uppercase(),
                    _ => c,
                };
                let on = self.keys && (t.row, t.col) == (row, col);
                let lit = t.shift && (row, col) == (4, 0);
                g.rbox(k.x, k.y, k.w, k.h, if on { ink::ORANGE } else if lit { ink::BLUE } else { ink::RAISED });
                g.text(&c, k.cx(), k.cy(), if c.len() > 1 { 21.0 } else { 26.0 }, if on || lit { ink::DARK } else { ink::TEXT }).mid().bold();
            }
        }
    }

    // ---- once per frame ----
    /// Takes what happened since the last frame. Returns true while the screen keeps moving.
    pub fn frame(&mut self, ctx: &egui::Context, view: View) -> bool {
        self.s.frame();
        let now = self.s.now();
        let dt = ((now - self.last) as f32 / 1000.0).min(0.05);
        self.last = now;
        let mut ev = vec![];
        let front = ctx.input(|i| i.focused);
        if self.front && !front {
            self.input.clear(&mut ev);
            self.fine = false;
            if self.s.changed {
                self.s.autosave();
            }
        }
        self.front = front;
        let play = self.play_mode && self.menu.is_none() && self.typing.is_none();
        self.input.poll(front, || play, &mut ev);
        self.input.frame(now, &mut ev);
        if !ev.is_empty() || self.input.turn != 0.0 {
            self.keys = true;
        }
        for e in ev {
            self.event(e);
        }
        self.window_events(ctx, view);
        let t = self.input.turn;
        if t != 0.0 && self.menu.is_none() && self.typing.is_none() {
            if let Some(c) = self.focused().filter(|c| c.turns() || c.grid()) {
                c.turn(self, t * t.abs() * 55.0 * dt);
            }
        }
        self.fresh();
        self.s.lively() || self.input.holding() || !self.touch.is_empty() || self.typing.is_some()
    }
    fn window_events(&mut self, ctx: &egui::Context, view: View) {
        let (events, mods, dropped) = ctx.input(|i| (i.events.clone(), i.modifiers, i.raw.dropped_files.clone()));
        if let Some(f) = dropped.into_iter().next().map(|d| d.path().to_path_buf()) {
            self.drop_file(f);
        }
        for e in events {
            match e {
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => self.on_key(key, pressed, repeat, modifiers),
                egui::Event::Text(t) | egui::Event::Paste(t) if self.typing.is_some() => self.type_text(&t),
                egui::Event::Touch { id, phase, pos, .. } => {
                    self.fingers = true;
                    self.keys = false;
                    self.mouse = None;
                    let (x, y) = view.from_screen(pos);
                    let id = id.0 + 10;
                    match phase {
                        egui::TouchPhase::Start => self.touch_down(id, x, y),
                        egui::TouchPhase::Move => self.touch_move(id, x, y),
                        egui::TouchPhase::End => self.touch_up(id, x, y),
                        egui::TouchPhase::Cancel => self.touch_up(id, -1.0, -1.0),
                    }
                }
                // a touch also arrives as a mouse; it is used only once
                egui::Event::PointerMoved(pos) if !self.fingers => {
                    let p = view.from_screen(pos);
                    if self.mouse.is_some_and(|m| (m.0 - p.0).abs() + (m.1 - p.1).abs() > 2.0) {
                        self.keys = false;
                    }
                    self.mouse = Some(p);
                    self.touch_move(0, p.0, p.1);
                }
                egui::Event::PointerButton { pos, button, pressed, .. } if !self.fingers => {
                    self.keys = false;
                    let p = view.from_screen(pos);
                    self.mouse = Some(p);
                    match (button, pressed) {
                        (egui::PointerButton::Primary, true) => self.touch_down(0, p.0, p.1),
                        (egui::PointerButton::Primary, false) => self.touch_up(0, p.0, p.1),
                        (egui::PointerButton::Secondary, true) => self.right_click(p.0, p.1),
                        _ => {}
                    }
                }
                egui::Event::PointerGone => {
                    self.mouse = None;
                    if !ctx.input(|i| i.any_touches()) {
                        self.fingers = false;
                    }
                }
                egui::Event::MouseWheel { unit, delta, .. } => {
                    self.fingers = false;
                    let k = if unit == egui::MouseWheelUnit::Point { 1.0 / 40.0 } else { 1.0 };
                    // with Shift held, systems send the wheel sideways
                    let (dx, dy) = if mods.shift && delta.y == 0.0 { (0.0, delta.x) } else { (delta.x, delta.y) };
                    self.wheel(dy * k, dx * k);
                }
                _ => {}
            }
        }
        if mods.shift != self.shift {
            self.shift = mods.shift;
            self.fine = mods.shift;
        }
        if self.fingers && !ctx.input(|i| i.any_touches()) && ctx.input(|i| i.pointer.delta().length() > 3.0) {
            self.fingers = false;
        }
    }
    pub fn drop_file(&mut self, f: PathBuf) {
        let bundle = f.extension().is_some_and(|x| x.eq_ignore_ascii_case(crate::files::BUNDLE) || x.eq_ignore_ascii_case("json"));
        if bundle {
            pages::setup::keep(self, move |a| a.s.open_bundle(&f));
        } else if self.s.t().drum() {
            self.s.import(f, self.s.pad);
        } else {
            self.s.say("Choose a drum track first, then drop the sample again");
        }
    }
    fn on_key(&mut self, key: Key, down: bool, repeat: bool, m: egui::Modifiers) {
        if down && m.command {
            if self.typing.is_none() && self.menu.is_none() && !repeat {
                match key {
                    Key::Z if m.shift => self.s.redo(),
                    Key::Z => self.s.undo(),
                    Key::Y => self.s.redo(),
                    Key::S => pages::setup::save(self, |_| {}),
                    _ => {}
                }
            }
            return;
        }
        if down && key == Key::F11 && !repeat {
            return self.full = Some(true);
        }
        if self.typing.is_some() {
            if down {
                match key {
                    Key::Enter => self.type_done(),
                    Key::Escape => self.typing = None,
                    Key::Backspace => self.type_back(),
                    Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
                        self.keys = true;
                        self.act([Act::Up, Act::Down, Act::Left, Act::Right][[Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight].iter().position(|k| *k == key).unwrap_or(0)], true, repeat);
                    }
                    _ => {}
                }
            }
            return;
        }
        if repeat {
            return;
        }
        let mut ev = vec![];
        self.input.key(key, down, self.play_mode && self.menu.is_none(), &mut ev);
        for e in ev {
            // space, record and notes do not turn the focus edge on
            self.keys |= matches!(e, Ev::Act(x, ..) if x <= Act::Fine);
            self.event(e);
        }
    }

    // ---- buttons ----
    pub fn event(&mut self, e: Ev) {
        match e {
            Ev::Act(x, down, repeat) => self.act(x, down, repeat),
            Ev::Pad(i, true) => self.s.pad_down(1000 + i as u64, i, None),
            Ev::Pad(i, false) => self.s.pad_up(1000 + i as u64),
            Ev::Octave(d) => {
                if !self.s.t().drum() {
                    let o = (self.s.t().octave + d).clamp(0, 7);
                    self.s.t_mut().octave = o;
                    self.s.say(format!("Octave {o}"));
                }
            }
            Ev::Caught(b) => pages::setup::caught(self, b),
        }
    }
    pub fn act(&mut self, x: Act, down: bool, repeat: bool) {
        if x == Act::Fine {
            self.fine = down;
        }
        if self.typing.is_some() {
            return self.act_typing(x, down);
        }
        if self.menu.is_some() {
            return self.act_menu(x, down);
        }
        if down && !repeat {
            match x {
                Act::PageL => return self.open(self.at + PAGES - 1),
                Act::PageR => return self.open(self.at + 1),
                Act::Play => return self.s.toggle(),
                Act::Mode => return self.toggle_play_mode(),
                Act::Rec => return self.s.toggle_rec(),
                Act::Undo => return self.s.undo(),
                Act::TrackL | Act::TrackR => {
                    let n = self.bus_count();
                    let i = (0..n).find(|i| nth_bus(*i) == self.s.bus).unwrap_or(0);
                    return self.pick_bus(nth_bus((i + if x == Act::TrackR { 1 } else { n - 1 }) % n));
                }
                _ => {}
            }
        }
        let c = self.focused();
        if let Some(c) = &c
            && c.grid()
            && self.inside
            && self.bar_focus.is_empty()
        {
            if c.act(self, x, down) {
                return self.fresh();
            }
            if x == Act::Back && down {
                self.inside = false;
                return;
            }
        }
        if pages::act(self, x, down) {
            return;
        }
        let Some(c) = c else { return };
        if x == Act::Ok {
            if !down {
                if self.ok_held && !self.ok_used {
                    if self.editing {
                        self.editing = false;
                    } else if c.opens(self) {
                        c.press(self);
                    } else {
                        self.editing = true;
                    }
                }
                self.ok_held = false;
            } else if c.grid() {
                self.inside = true;
            } else if c.turns() {
                self.ok_held = true;
                self.ok_used = false;
            } else {
                c.press(self);
            }
            return self.fresh();
        }
        if !down {
            return;
        }
        if c.turns() && (self.ok_held || self.editing) {
            match x {
                Act::Left | Act::Right => {
                    self.ok_used = true;
                    c.turn(self, if x == Act::Right { 1.0 } else { -1.0 });
                    return self.fresh();
                }
                Act::Back => return self.editing = false,
                Act::Alt => return c.alt(self),
                Act::Up | Act::Down if self.ok_held => return,
                _ => {}
            }
        }
        match x {
            Act::Up | Act::Down | Act::Left | Act::Right => self.walk(x, &c),
            Act::Alt => c.alt(self),
            Act::Back => self.bar_focus.clear(),
            _ => {}
        }
        self.fresh();
    }
    fn act_menu(&mut self, x: Act, down: bool) {
        let Some(m) = self.menu.as_mut().filter(|_| down) else { return };
        let n = m.items.len();
        match x {
            Act::Up => m.sel = (m.sel + n - 1) % n,
            Act::Down => m.sel = (m.sel + 1) % n,
            Act::Left if m.sel >= m.rows => m.sel -= m.rows,
            Act::Right if (m.sel / m.rows) < (n - 1) / m.rows => m.sel = (m.sel + m.rows).min(n - 1),
            Act::Ok => {
                let k = m.sel;
                return self.picked(k);
            }
            Act::Back | Act::Mode => return self.menu = None,
            _ => {}
        }
        m.show();
    }
    fn act_typing(&mut self, x: Act, down: bool) {
        let Some(t) = self.typing.as_mut().filter(|_| down) else { return };
        let n = if t.row < 4 { 10 } else { 4 };
        match x {
            Act::Left => t.col = (t.col + n - 1) % n,
            Act::Right => t.col = (t.col + 1) % n,
            Act::Up | Act::Down => {
                let r = (t.row + if x == Act::Down { 1 } else { 4 }) % 5;
                if t.row == 4 && r != 4 {
                    t.col = t.col * 5 / 2 + 1;
                } else if r == 4 && t.row != 4 {
                    t.col = t.col * 2 / 5;
                }
                t.row = r;
            }
            Act::Ok => {
                let (r, c) = (t.row, t.col);
                self.type_key(r, c);
            }
            Act::Alt => self.type_back(),
            Act::Fine => t.shift = !t.shift,
            Act::Back => self.typing = None,
            Act::Play => self.type_done(),
            _ => {}
        }
    }
    /// Moves to the nearest control in a direction; things straight ahead win over things to the side.
    fn walk(&mut self, x: Act, from: &C) {
        self.editing = false;
        let f = from.at();
        let side = matches!(x, Act::Left | Act::Right);
        let mut best: Option<(f32, C)> = None;
        for c in self.bar.iter().chain(&self.ctls) {
            let t = c.at();
            if Rc::ptr_eq(c, from) || t.key == f.key {
                continue;
            }
            let along = match x {
                Act::Right => t.x - (f.x + f.w),
                Act::Left => f.x - (t.x + t.w),
                Act::Down => t.y - (f.y + f.h),
                _ => f.y - (t.y + t.h),
            };
            let (gap, off) = if side { ((t.y - (f.y + f.h)).max(f.y - (t.y + t.h)), t.cy() - f.cy()) } else { ((t.x - (f.x + f.w)).max(f.x - (t.x + t.w)), t.cx() - f.cx()) };
            let gap = gap.max(0.0);
            if along < -12.0 || (side && gap > 0.0) {
                continue;
            }
            let k = along.max(0.0) + gap * 2.2 + off.abs() * 0.25;
            if best.as_ref().is_none_or(|b| k < b.0) {
                best = Some((k, c.clone()));
            }
        }
        if let Some((_, c)) = best {
            self.focus_on(&c);
        }
    }

    // ---- touch and mouse ----
    fn find(&self, x: f32, y: f32) -> Option<C> {
        self.bar.iter().chain(self.ctls.iter().rev()).find(|c| c.at().has(x, y)).cloned()
    }
    pub fn touch_down(&mut self, id: u64, x: f32, y: f32) {
        if self.typing.is_some() {
            for row in 0..5 {
                for col in 0..if row < 4 { 10 } else { 4 } {
                    if key_at(row, col).has(x, y) {
                        return self.type_key(row, col);
                    }
                }
            }
            return;
        }
        if let Some(m) = &self.menu {
            if self.menu_touch.is_none() {
                self.menu_touch = Some((y, m.top, false));
            }
            return;
        }
        if (68.0..130.0).contains(&y) && (0.0..W).contains(&x) {
            return self.open((x / (W / PAGES as f32)) as usize);
        }
        if self.tracks() > 0 && (131.0..190.0).contains(&y) && (0.0..W).contains(&x) {
            return self.pick_bus(nth_bus((x / (W / self.bus_count() as f32)) as usize));
        }
        let Some(c) = self.find(x, y) else { return };
        self.touch.insert(id, c.clone());
        self.focus_on(&c);
        if c.grid() {
            self.inside = true;
        }
        c.down(self, x, y, id);
    }
    pub fn touch_move(&mut self, id: u64, x: f32, y: f32) {
        if let Some(m) = &mut self.menu {
            if let Some((y0, top, moved)) = &mut self.menu_touch
                && m.rows > m.seen
            {
                let n = (*top as i32 + round((*y0 - y) / RH)).clamp(0, (m.rows - m.seen) as i32) as usize;
                if n != m.top {
                    m.top = n;
                    *moved = true;
                }
            }
        } else if let Some(c) = self.touch.get(&id).cloned() {
            c.drag(self, x, y, id);
        }
    }
    pub fn touch_up(&mut self, id: u64, x: f32, y: f32) {
        if let Some(m) = &self.menu {
            let Some((_, _, false)) = self.menu_touch.take() else { return };
            if !m.at.has(x, y) {
                self.menu = None;
            } else if let Some(k) = m.hit(x, y) {
                self.picked(k);
            }
        } else if let Some(c) = self.touch.remove(&id) {
            c.up(self, x, y, id, c.at().has(x, y));
            self.fresh();
        }
    }
    pub fn right_click(&mut self, x: f32, y: f32) {
        if self.typing.is_some() {
        } else if self.menu.is_some() {
            self.menu = None;
        } else if let Some(c) = self.find(x, y) {
            self.focus_on(&c);
            if c.grid() {
                self.inside = true;
                pages::right_click(self, x, y);
            } else if !pages::options(self) {
                c.alt(self);
            }
            self.fresh();
        }
    }
    pub fn wheel(&mut self, d: f32, sideways: f32) {
        if let Some(m) = &mut self.menu {
            if m.rows > m.seen && d != 0.0 {
                m.top = (m.top as i32 - if d > 0.0 { 1 } else { -1 }).clamp(0, (m.rows - m.seen) as i32) as usize;
            }
        } else if self.typing.is_none()
            && let Some((x, y)) = self.mouse
            && let Some(c) = self.find(x, y)
        {
            c.wheel(self, d, sideways);
            self.fresh();
        }
    }
    /// For tests and pictures: where the mouse is.
    pub fn point(&mut self, x: f32, y: f32) {
        self.mouse = Some((x, y));
    }
}
fn nth_bus(i: usize) -> usize {
    match i {
        0..TRACKS => i,
        8 => RET_A,
        9 => RET_B,
        _ => MASTER,
    }
}

fn bar() -> Vec<C> {
    let at = |k: &str, x: f32, w: f32| At::new(k, x, 8.0, w, 52.0);
    let none = |_: &App| String::new();
    vec![
        Rc::new(button(at("play", 8.0, 84.0), none, |a| a.s.toggle()).on(ink::GREEN, |a| a.s.live.playing).icon(|g, a, t| {
            if a.s.live.playing { g.block(t.cx(), t.cy(), 20.0, 20.0, ink::DARK, 2.0) } else { g.tri(t.cx(), t.cy(), 13.0, 0, ink::GREEN) }
        })),
        Rc::new(button(at("rec", 98.0, 70.0), none, |a| a.s.toggle_rec()).on(ink::RED, |a| a.s.rec).icon(|g, a, t| g.dot(t.cx(), t.cy(), 11.0, if a.s.rec { ink::DARK } else { ink::RED }))),
        Rc::new(field(at("bpm", 176.0, 130.0), "", |a| format!("{:.1} bpm", a.s.p.bpm), |a, d| a.s.set_bpm(a.s.p.bpm + d)).reset(|a| a.s.set_bpm(120.0))),
        Rc::new(field(at("swing", 312.0, 130.0), "Swing", |a| round(a.s.p.swing * 100.0).to_string(), |a, d| a.s.set_swing(a.s.p.swing + d * 0.02)).reset(|a| a.s.set_swing(0.0))),
        Rc::new(label(at("metro", 448.0, 76.0), "Click", |a| a.s.set_metro(!a.s.metro())).on(ink::BLUE, |a| a.s.metro()).size(20.0)),
        Rc::new(button(at("song", 530.0, 96.0), |a| if a.s.p.song_mode { "SONG" } else { "CLIPS" }.into(), |a| a.s.set_song(!a.s.p.song_mode)).on(ink::BLUE, |a| a.s.p.song_mode).size(20.0)),
        Rc::new(label(at("undo", 850.0, 84.0), "Undo", |a| a.s.undo()).size(20.0)),
        Rc::new(label(at("redo", 940.0, 84.0), "Redo", |a| a.s.redo()).size(20.0)),
        Rc::new(button(at("mode", 1030.0, 142.0), |a| if a.play_mode { "PLAY MODE" } else { "Play mode" }.into(), |a| a.toggle_play_mode()).on(ink::YELLOW, |a| a.play_mode).size(20.0)),
    ]
}
/// The small list of numbers a zoom or length steps through.
pub fn step_in(list: &[i32], now: i32, d: f32, or: usize) -> i32 {
    let i = list.iter().position(|x| *x == now).unwrap_or(or) as i32 + round(d).clamp(-1, 1);
    list[i.clamp(0, list.len() as i32 - 1) as usize]
}
/// Whether the kick, snare and so on of a pad is a sample, and what to call it.
pub fn pad_name(a: &App, pad: usize) -> String {
    let t = a.s.t();
    let m = round(t.v[p::drum(pad, 0)]);
    match &t.samples[pad] {
        Some(n) if m == crate::params::SAMPLE => n.trim_end_matches(".wav").into(),
        _ => crate::params::MODELS[m.clamp(0, 17) as usize].into(),
    }
}
