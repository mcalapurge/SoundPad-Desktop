//! The whole app without a window or a sound card, used the way a player does.
#![allow(dead_code)]
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};
use soundpad::engine::BUSES;
use soundpad::files::Paths;
use soundpad::gfx::{self, Gfx, View};
use soundpad::input::{Raw, btn};
use soundpad::studio::Studio;
use soundpad::ui::App;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub struct T {
    pub a: App,
    pub ctx: egui::Context,
    pub tx: Sender<Raw>,
    pub ev: Vec<Event>,
    pub size: (f32, f32),
    pub mods: Modifiers,
    pub peak: [f32; BUSES],
}
pub fn home(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("soundpad-app-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}
impl T {
    pub fn new(n: &str) -> T {
        T::at(home(n))
    }
    pub fn at(d: PathBuf) -> T {
        let mut a = App::new(Studio::new(Paths::at(d), false));
        a.reveal = false;
        let tx = a.input.line();
        let ctx = egui::Context::default();
        ctx.set_fonts(gfx::fonts());
        let mut t = T { a, ctx, tx, ev: vec![], size: (1280.0, 720.0), mods: Modifiers::NONE, peak: [0.0; BUSES] };
        t.frames(3);
        t
    }
    pub fn frame(&mut self) {
        let b = self.a.s.pump(512);
        assert!(b.iter().all(|x| x.is_finite() && x.abs() < 8.0), "the sound went wrong");
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(self.size.0, self.size.1));
        let raw = RawInput { screen_rect: Some(r), events: std::mem::take(&mut self.ev), focused: true, ..Default::default() };
        let a = &mut self.a;
        let mut o = self.ctx.run_ui(raw, |ui| {
            let (ctx, v) = (ui.ctx().clone(), View::fit(r));
            a.frame(&ctx, v);
            a.draw(&Gfx { p: ctx.layer_painter(egui::LayerId::background()), v });
        });
        o.textures_delta.clear();
        assert!(!self.ctx.tessellate(o.shapes, o.pixels_per_point).is_empty());
        for b in 0..BUSES {
            self.peak[b] = self.peak[b].max(self.a.s.live.peak[b][0]);
        }
    }
    pub fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.frame());
    }
    pub fn until(&mut self, what: &str, f: impl Fn(&mut T) -> bool) {
        let t = Instant::now();
        while !f(self) {
            assert!(t.elapsed() < Duration::from_secs(60), "waited for: {what}");
            self.frame();
        }
    }
    pub fn down(&mut self, b: i32) {
        self.tx.send(Raw::Btn(b, true)).unwrap();
        self.frame();
    }
    pub fn up(&mut self, b: i32) {
        self.tx.send(Raw::Btn(b, false)).unwrap();
        self.frame();
    }
    pub fn press(&mut self, all: &[i32]) {
        for b in all {
            self.down(*b);
            self.up(*b);
        }
    }
    /// Holds the right stick for a while.
    pub fn stick(&mut self, v: f32) {
        self.tx.send(Raw::Axis(2, v)).unwrap();
        for _ in 0..12 {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
        }
        self.tx.send(Raw::Axis(2, 0.0)).unwrap();
        self.frame();
    }
    pub fn place(&self, x: f32, y: f32) -> egui::Pos2 {
        let v = View::fit(Rect::from_min_size(pos2(0.0, 0.0), vec2(self.size.0, self.size.1)));
        pos2(v.o.x + x * v.sc * v.kx, v.o.y + y * v.sc)
    }
    pub fn mouse(&mut self, b: PointerButton, on: bool, x: f32, y: f32) {
        let pos = self.place(x, y);
        self.ev.push(Event::PointerMoved(pos));
        self.ev.push(Event::PointerButton { pos, button: b, pressed: on, modifiers: self.mods });
        self.frame();
    }
    pub fn click(&mut self, x: f32, y: f32) {
        self.mouse(PointerButton::Primary, true, x, y);
        self.mouse(PointerButton::Primary, false, x, y);
    }
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.mouse(PointerButton::Primary, true, from.0, from.1);
        for i in 1..=10 {
            let k = i as f32 / 10.0;
            self.ev.push(Event::PointerMoved(self.place(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)));
            self.frame();
        }
        self.mouse(PointerButton::Primary, false, to.0, to.1);
    }
    pub fn touch(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32) {
        self.ev.push(Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos: self.place(x, y), force: None });
        self.frame();
    }
    pub fn key(&mut self, k: Key) {
        for pressed in [true, false] {
            self.ev.push(Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: self.mods });
            self.frame();
        }
    }
    pub fn focus(&mut self, k: &str) {
        let c = self.a.ctl(k).unwrap_or_else(|| panic!("no control {k} on page {}", self.a.at));
        self.a.focus_on(&c);
    }
    pub fn mid(&self, k: &str) -> (f32, f32) {
        let c = self.a.ctl(k).unwrap_or_else(|| panic!("no control {k}"));
        (c.at().cx(), c.at().cy())
    }
    pub fn open(&mut self, track: usize, slot: usize, page: &str) {
        self.a.pick_bus(track);
        self.a.s.slot[track] = slot;
        self.a.goto(page);
        self.a.relayout();
        self.frame();
    }
    /// Goes to a control and presses A.
    pub fn tap(&mut self, k: &str) {
        self.focus(k);
        self.press(&[btn::A]);
    }
    /// Chooses the entry of the open menu that starts with these words.
    pub fn pick(&mut self, what: &str) {
        let m = self.a.menu.as_mut().unwrap_or_else(|| panic!("no menu to pick {what} from: {}", self.a.s.message));
        m.sel = m.items.iter().position(|i| i.starts_with(what)).unwrap_or_else(|| panic!("no {what} in {:?}", m.items));
        self.press(&[btn::A]);
    }
    /// Answers the question for a text.
    pub fn write(&mut self, s: &str) {
        assert!(self.a.typing.is_some(), "nothing asks for a text");
        self.ev.push(Event::Text(s.into()));
        self.frame();
        self.key(Key::Enter);
    }
    pub fn notes(&self) -> Vec<soundpad::model::Note> {
        self.a.s.clip().map(|c| c.notes.clone()).unwrap_or_default()
    }
}
