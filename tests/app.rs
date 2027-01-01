//! Uses the app the way a player does: with a gamepad, keys, mouse and fingers. No window and no sound card needed.
use eframe::egui::{self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};
use soundpad::engine::{BAR, BUSES, MASTER, STEP, TRACKS, p};
use soundpad::files::{Paths, Pcm, read_wav, write_wav};
use soundpad::gfx::{self, Gfx, View};
use soundpad::input::{Act, Raw, Source, btn};
use soundpad::model::Project;
use soundpad::params;
use soundpad::rng::Random;
use soundpad::studio::Studio;
use soundpad::theory;
use soundpad::ui::App;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

struct T {
    a: App,
    ctx: egui::Context,
    tx: Sender<Raw>,
    ev: Vec<Event>,
    size: (f32, f32),
    mods: Modifiers,
    peak: [f32; BUSES],
}
fn home(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("soundpad-app-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}
impl T {
    fn new(n: &str) -> T {
        T::at(home(n))
    }
    fn at(d: PathBuf) -> T {
        let mut a = App::new(Studio::new(Paths::at(d), false));
        a.reveal = false;
        let tx = a.input.line();
        let ctx = egui::Context::default();
        ctx.set_fonts(gfx::fonts());
        let mut t = T { a, ctx, tx, ev: vec![], size: (1280.0, 720.0), mods: Modifiers::NONE, peak: [0.0; BUSES] };
        t.frames(3);
        t
    }
    fn frame(&mut self) {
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
    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.frame());
    }
    fn until(&mut self, what: &str, f: impl Fn(&mut T) -> bool) {
        let t = Instant::now();
        while !f(self) {
            assert!(t.elapsed() < Duration::from_secs(60), "waited for: {what}");
            self.frame();
        }
    }
    fn down(&mut self, b: i32) {
        self.tx.send(Raw::Btn(b, true)).unwrap();
        self.frame();
    }
    fn up(&mut self, b: i32) {
        self.tx.send(Raw::Btn(b, false)).unwrap();
        self.frame();
    }
    fn press(&mut self, all: &[i32]) {
        for b in all {
            self.down(*b);
            self.up(*b);
        }
    }
    /// Holds the right stick for a while.
    fn stick(&mut self, v: f32) {
        self.tx.send(Raw::Axis(2, v)).unwrap();
        for _ in 0..12 {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
        }
        self.tx.send(Raw::Axis(2, 0.0)).unwrap();
        self.frame();
    }
    fn place(&self, x: f32, y: f32) -> egui::Pos2 {
        let v = View::fit(Rect::from_min_size(pos2(0.0, 0.0), vec2(self.size.0, self.size.1)));
        pos2(v.o.x + x * v.sc * v.kx, v.o.y + y * v.sc)
    }
    fn mouse(&mut self, b: PointerButton, on: bool, x: f32, y: f32) {
        let pos = self.place(x, y);
        self.ev.push(Event::PointerMoved(pos));
        self.ev.push(Event::PointerButton { pos, button: b, pressed: on, modifiers: self.mods });
        self.frame();
    }
    fn click(&mut self, x: f32, y: f32) {
        self.mouse(PointerButton::Primary, true, x, y);
        self.mouse(PointerButton::Primary, false, x, y);
    }
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.mouse(PointerButton::Primary, true, from.0, from.1);
        for i in 1..=10 {
            let k = i as f32 / 10.0;
            self.ev.push(Event::PointerMoved(self.place(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)));
            self.frame();
        }
        self.mouse(PointerButton::Primary, false, to.0, to.1);
    }
    fn touch(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32) {
        self.ev.push(Event::Touch { device_id: TouchDeviceId(1), id: TouchId(id), phase, pos: self.place(x, y), force: None });
        self.frame();
    }
    fn key(&mut self, k: Key) {
        for pressed in [true, false] {
            self.ev.push(Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: self.mods });
            self.frame();
        }
    }
    fn focus(&mut self, k: &str) {
        let c = self.a.ctl(k).unwrap_or_else(|| panic!("no control {k} on page {}", self.a.at));
        self.a.focus_on(&c);
    }
    fn mid(&self, k: &str) -> (f32, f32) {
        let c = self.a.ctl(k).unwrap_or_else(|| panic!("no control {k}"));
        (c.at().cx(), c.at().cy())
    }
    fn open(&mut self, track: usize, slot: usize, page: &str) {
        self.a.pick_bus(track);
        self.a.s.slot[track] = slot;
        self.a.goto(page);
        self.a.relayout();
        self.frame();
    }
    fn notes(&self) -> Vec<soundpad::model::Note> {
        self.a.s.clip().map(|c| c.notes.clone()).unwrap_or_default()
    }
}

#[test]
fn plays_and_stops() {
    let mut t = T::new("play");
    t.press(&[btn::START]);
    t.until("sound", |t| t.a.s.live.playing && t.a.s.live.peak[MASTER][0] > 0.05);
    t.press(&[btn::START]);
    t.until("stop", |t| !t.a.s.live.playing);
    t.until("silence", |t| t.a.s.live.peak[MASTER][0] < 0.01);
}

#[test]
fn every_page_draws_at_every_shape() {
    let mut t = T::new("draw");
    for size in [(1280.0, 960.0), (1920.0, 1080.0), (1280.0, 800.0), (640.0, 400.0), (3440.0, 1440.0), (500.0, 900.0)] {
        t.size = size;
        for track in [0, 4] {
            for page in soundpad::pages::NAMES {
                t.open(track, 0, page);
                t.frames(2);
                assert_eq!(soundpad::pages::NAMES[t.a.at], page);
            }
        }
    }
}

#[test]
fn every_control_can_be_reached_with_the_dpad() {
    let mut t = T::new("walk");
    for page in 0..soundpad::pages::PAGES {
        t.a.open(page);
        for track in [0, 4] {
            t.a.pick_bus(track);
            t.a.inside = false;
            let all: Vec<String> = t.a.ctls.iter().map(|c| c.at().key.clone()).collect();
            let mut seen = std::collections::BTreeSet::new();
            let mut todo = vec![all[0].clone()];
            while let Some(k) = todo.pop() {
                if !seen.insert(k.clone()) {
                    continue;
                }
                for d in [Act::Up, Act::Down, Act::Left, Act::Right] {
                    let Some(c) = t.a.ctl(&k) else { continue };
                    t.a.focus_on(&c);
                    t.a.inside = false;
                    t.a.act(d, true, false);
                    t.a.act(d, false, false);
                    if let Some(c) = t.a.focused() {
                        todo.push(c.at().key.clone());
                    }
                }
            }
            let miss: Vec<_> = all.iter().filter(|k| !seen.contains(*k)).collect();
            assert!(miss.is_empty(), "page {page}, track {track}: {miss:?}");
        }
    }
}

#[test]
fn piano_roll_with_buttons() {
    let mut t = T::new("roll");
    t.open(4, 6, "NOTES");
    t.press(&[btn::A]);
    assert_eq!(t.notes().len(), 1);
    let n = t.notes()[0].clone();
    assert!(theory::in_scale(n.pitch, t.a.s.p.root, t.a.s.p.sc()));
    t.down(btn::A);
    t.press(&[btn::RIGHT, btn::UP]);
    t.up(btn::A);
    let m = t.notes()[0].clone();
    assert_eq!(m.start, n.start + STEP);
    assert!(m.pitch > n.pitch);
    t.down(btn::Y);
    t.press(&[btn::RIGHT]);
    t.up(btn::Y);
    assert_eq!(t.notes()[0].len, m.len + STEP);
    t.stick(-1.0);
    assert!(t.notes()[0].vel < m.vel);
    t.press(&[btn::X]);
    assert!(t.notes().is_empty());
    t.a.s.undo();
    assert_eq!(t.notes().len(), 1);
    t.down(btn::Y);
    t.press(&[btn::A]);
    t.up(btn::Y);
    assert!(!t.notes().is_empty());
}

#[test]
fn making_a_clip_with_its_first_note_is_one_undo_step() {
    let mut t = T::new("undo");
    t.open(4, 6, "NOTES");
    t.press(&[btn::A]);
    assert_eq!(t.notes().len(), 1);
    t.a.s.undo();
    assert!(t.a.s.clip().is_none());
    t.a.s.redo();
    assert_eq!(t.notes().len(), 1);
}

#[test]
fn piano_roll_with_the_mouse() {
    let mut t = T::new("mouse");
    t.open(4, 6, "NOTES");
    // draw: the note grows while dragging
    t.drag((100.0, 400.0), (330.0, 400.0));
    let n = t.notes();
    assert_eq!(n.len(), 1);
    assert!(n[0].start == 0 && n[0].len > STEP * 2, "{n:?}");
    // move it up and to the right
    t.drag((120.0, 400.0), (120.0 + 1182.0 / 32.0 * 4.0, 300.0));
    let m = t.notes();
    assert_eq!((m.len(), m[0].start, m[0].len), (1, STEP * 4, n[0].len));
    assert!(m[0].pitch > n[0].pitch);
    // right click removes it
    t.mouse(PointerButton::Secondary, true, 300.0, 300.0);
    t.mouse(PointerButton::Secondary, false, 300.0, 300.0);
    assert!(t.notes().is_empty());
}

#[test]
fn two_fingers_scroll_and_do_not_draw() {
    let mut t = T::new("fingers");
    t.open(4, 0, "NOTES");
    let n = t.notes();
    for (id, x) in [(1, 300.0), (2, 600.0)] {
        t.touch(id, TouchPhase::Start, x, 330.0);
    }
    for i in 1..8 {
        for (id, x) in [(1, 300.0), (2, 600.0)] {
            t.touch(id, TouchPhase::Move, x, 330.0 + i as f32 * 20.0);
        }
    }
    for id in [1, 2] {
        t.touch(id, TouchPhase::End, 400.0, 470.0);
    }
    assert_eq!(t.notes(), n);
}

#[test]
fn several_pads_at_once_by_touch() {
    let mut t = T::new("chord");
    t.open(4, 0, "PADS");
    for id in 0..4u64 {
        let (x, y) = t.mid(&format!("pad{}", id * 2));
        t.touch(id, TouchPhase::Start, x, y);
    }
    assert_eq!((0..16).filter(|i| t.a.s.is_down(*i)).count(), 4);
    t.touch(0, TouchPhase::End, 0.0, 0.0);
    assert!(!t.a.s.is_down(0) && t.a.s.is_down(2));
    for id in 1..4 {
        t.touch(id, TouchPhase::End, 0.0, 0.0);
    }
    assert!((0..16).all(|i| !t.a.s.is_down(i)));
}

#[test]
fn steps_with_mouse_and_buttons() {
    let mut t = T::new("steps");
    t.open(0, 7, "NOTES");
    t.click(230.0, 296.0);
    let n = t.notes();
    assert_eq!((n.len(), n[0].start, n[0].pitch, n[0].vel), (1, 0, 0, 100));
    t.click(230.0, 296.0);
    assert!(t.notes().is_empty());
    t.drag((230.0, 362.0), (431.0, 362.0));
    assert_eq!(t.notes().iter().filter(|n| n.pitch == 1).count(), 4);
    t.press(&[btn::DOWN, btn::A]);
    assert_eq!(t.notes().iter().filter(|n| n.pitch == 2).count(), 1);
}

#[test]
fn knobs_turn_every_way() {
    let mut t = T::new("knobs");
    t.open(6, 0, "SOUND");
    let (id, k) = (p::LEVEL, format!("p6.{}", p::LEVEL));
    let v = |t: &T| t.a.s.get(6, id);
    t.focus(&k);
    let v0 = v(&t);
    t.stick(-1.0);
    let v1 = v(&t);
    assert!(v1 < v0, "{v0} {v1}");
    t.down(btn::A);
    t.press(&[btn::RIGHT, btn::RIGHT]);
    t.up(btn::A);
    let v2 = v(&t);
    assert!((v2 - v1 - 0.04).abs() < 0.002, "{v1} {v2}");
    let (x, y) = t.mid(&k);
    t.drag((x, y), (x, y + 80.0));
    let v3 = v(&t);
    assert!(v3 < v2 - 0.1);
    t.ev.push(Event::PointerMoved(t.place(x, y)));
    t.ev.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, 3.0), phase: TouchPhase::Move, modifiers: Modifiers::NONE });
    t.frame();
    assert!(v(&t) > v3);
    t.click(x, y);
    t.click(x, y);
    assert!((v(&t) - 0.8).abs() < 1e-3, "double click resets");
}

#[test]
fn buttons_can_be_remapped() {
    let d = home("map");
    let mut t = T::at(d.clone());
    t.a.goto("SETUP");
    t.focus("tab1");
    t.press(&[btn::A]);
    t.focus("nav4");
    t.press(&[btn::A, btn::B]);
    assert_eq!((t.a.input.nav_btn(4), t.a.input.nav_btn(5)), (btn::B, btn::A));
    drop(t);
    let t = T::at(d);
    assert_eq!(t.a.input.nav_btn(4), btn::B, "kept for next time");
}

#[test]
fn play_mode_records_notes_and_knobs() {
    let mut t = T::new("rec");
    t.a.s.prefs.set("countIn", false);
    t.open(4, 6, "SOUND");
    for i in 0..TRACKS {
        t.a.s.launch(i, None);
    }
    t.press(&[btn::L3]);
    t.until("recording", |t| t.a.s.rec && t.a.s.live.playing && t.a.s.live.slot[4] == 6);
    t.press(&[btn::SELECT]);
    assert!(t.a.play_mode);
    for b in [btn::LEFT, btn::A] {
        t.down(b);
        t.frames(20);
        t.up(b);
        t.frames(20);
    }
    t.until("two notes", |t| t.notes().len() == 2);
    assert!(t.notes().iter().all(|n| n.start % STEP == 0));
    for i in 0..40 {
        t.a.s.set(4, p::CUT, 0.3 + i as f32 * 0.01);
        t.frames(5);
    }
    assert!(t.a.s.clip().unwrap().lanes[&p::CUT].iter().filter(|v| !v.is_nan()).count() >= 4);
    t.press(&[btn::SELECT, btn::START]);
    t.until("stop", |t| !t.a.s.live.playing && !t.a.s.rec);
}

#[test]
fn play_mode_with_the_keyboard() {
    let mut t = T::new("keys");
    t.a.pick_bus(4);
    t.key(Key::Tab);
    assert!(t.a.play_mode);
    t.ev.push(Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    t.frame();
    assert!(t.a.s.is_down(0));
    t.ev.push(Event::Key { key: Key::Z, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    t.frame();
    assert!(!t.a.s.is_down(0));
    t.key(Key::Tab);
    t.key(Key::E);
    assert_eq!(t.a.at, 1);
}

#[test]
fn samples_are_imported_and_travel_in_a_file() {
    let d = home("sample");
    let mut t = T::at(d.clone());
    let l: Vec<f32> = (0..12000).map(|i| (i as f32 * 0.06).sin() * 0.7).collect();
    write_wav(&d.join("My Snap!.wav"), &Pcm { r: l.clone(), l, rate: 44100 }).unwrap();
    t.a.pick_bus(0);
    t.a.s.import(d.join("My Snap!.wav"), 5);
    t.until("sample", |t| t.a.s.t().samples[5].is_some());
    assert_eq!(t.a.s.t().v[p::drum(5, 0)] as usize, params::SAMPLE as usize);
    t.frames(150);
    t.peak = [0.0; BUSES];
    t.a.s.pad_down(1, 5, Some(1.0));
    t.frames(10);
    assert!(t.peak[0] > 0.1);
    t.a.s.pad_up(1);
    // through the buttons on the SETUP page, to another device
    t.a.goto("SETUP");
    let f = d.join("x.soundpad");
    *t.a.answer.borrow_mut() = Some(f.clone());
    t.focus("fsave");
    t.press(&[btn::A]);
    assert!(f.exists());
    let want = t.a.s.p.json();
    let mut u = T::new("sample2");
    *u.a.answer.borrow_mut() = Some(f);
    u.a.goto("SETUP");
    u.focus("fopen");
    u.press(&[btn::A]);
    assert_eq!(u.a.s.p.json(), want);
    assert_eq!(u.a.s.samples.names(), ["My Snap.wav"]);
}

#[test]
fn gaming_mode_opens_no_file_windows() {
    let mut t = T::new("gaming");
    t.a.gaming = true;
    t.a.goto("SETUP");
    for _ in 0..2 {
        t.focus("fsave");
        t.press(&[btn::A]);
    }
    let n = std::fs::read_dir(&t.a.s.paths.music).unwrap().filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "soundpad")).count();
    assert_eq!(n, 2); // the first one is not overwritten
    let was = t.a.s.p.json();
    t.focus("fopen");
    t.press(&[btn::A]);
    assert_eq!(t.a.s.p.json(), was);
    // a folder that cannot be made gives a message
    std::fs::remove_dir_all(&t.a.s.paths.music).unwrap();
    std::fs::write(&t.a.s.paths.music, "in the way").unwrap();
    t.focus("fsave");
    t.press(&[btn::A]);
    assert!(t.a.s.message.starts_with("Could not save"), "{}", t.a.s.message);
}

#[test]
fn steam_gamepad_takes_over_from_the_real_one() {
    let mut s = Source::default();
    assert_eq!(s.hear(false, false), (true, false));
    assert_eq!(s.hear(true, true), (true, true)); // Steam's pad arrives
    assert_eq!(s.hear(false, true), (false, false)); // the real one is not heard any more
    assert_eq!(s.hear(true, true), (true, false));
    assert_eq!(s.hear(false, false), (true, true)); // and is again once Steam's is gone
    // what the old one held is let go
    let mut t = T::new("switch");
    let at = t.a.at;
    t.tx.send(Raw::Btn(btn::RIGHT, true)).unwrap();
    t.tx.send(Raw::Axis(3, 1.0)).unwrap();
    t.frames(2);
    assert!(t.a.input.holding());
    t.tx.send(Raw::Switch).unwrap();
    t.frames(2);
    assert!(!t.a.input.holding() && t.a.at == at);
}

#[test]
fn saving_with_the_on_screen_keyboard() {
    let mut t = T::new("type");
    t.a.goto("SETUP");
    t.focus("save");
    t.press(&[btn::A]);
    assert!(t.a.typing.is_some());
    t.ev.push(Event::Text("My q".into()));
    t.frame();
    // the keys are laid out like a keyboard; OK is chosen at first
    t.press(&[btn::UP, btn::UP]);
    t.press(&[btn::A]);
    let name = t.a.typing.as_ref().unwrap().text.clone();
    assert_eq!(name.len(), 5, "{name}");
    t.key(Key::Enter);
    assert!(t.a.typing.is_none());
    assert_eq!(t.a.s.projects(), [name.clone()]);
    t.a.s.fresh(false);
    t.a.s.load(&name);
    assert_eq!(t.a.s.p.name, name);
}

#[test]
fn song_plays_the_timeline() {
    let mut t = T::new("song");
    t.a.s.set_song(true);
    t.press(&[btn::START]);
    t.until("drums", |t| t.a.s.live.playing && t.a.s.live.peak[0][0] > 0.05);
    t.a.s.seek(16);
    t.until("lead", |t| t.a.s.live.pos >= (16 * BAR) as f32 && t.a.s.live.peak[4][0] > 0.02);
}

#[test]
fn export_writes_audio() {
    let mut t = T::new("export");
    t.a.s.edit_song("", |p| p.tracks.iter_mut().for_each(|t| t.blocks.retain(|b| b.bar <= 3)));
    t.a.s.export(true);
    t.until("export", |t| t.a.s.busy.is_none());
    assert!(t.a.s.message.starts_with("Saved 3 files"), "{}", t.a.s.message);
    for f in std::fs::read_dir(&t.a.s.paths.music).unwrap() {
        let w = read_wav(&std::fs::read(f.unwrap().path()).unwrap()).unwrap();
        let secs = w.l.len() as f32 / 48000.0;
        assert!((secs - (4.0 * 4.0 * 60.0 / 126.0 + 4.0)).abs() < 0.1, "{secs}");
        let top = w.l.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!((0.06..=1.0).contains(&top), "{top}");
    }
}

#[test]
fn ideas_go_into_a_clip() {
    let mut t = T::new("ideas");
    t.open(5, 9, "IDEAS");
    for k in ["tab1", "new", "hear"] {
        t.focus(k);
        t.press(&[btn::A]);
    }
    assert!(t.a.s.previewing && t.a.s.clip().is_none());
    t.focus("write");
    t.press(&[btn::A]);
    assert!(t.notes().len() > 3);
}

#[test]
fn chords_can_be_changed_from_the_list() {
    let mut t = T::new("card");
    t.open(4, 0, "IDEAS");
    let was = t.a.s.p.chords.clone();
    t.focus("ch1");
    t.press(&[btn::A]);
    let m = t.a.menu.as_ref().expect("a list of chords");
    let n = m.items.len();
    assert_eq!(n, 7 + theory::CHORDS.len());
    t.press(&[btn::DOWN, btn::A]);
    assert_ne!(t.a.s.p.chords, was);
}

#[test]
fn the_open_project_is_kept() {
    let d = home("keep");
    let mut t = T::at(d.clone());
    t.a.s.set(2, p::CUT, 0.123);
    t.a.s.set_bpm(99.0);
    t.a.s.close();
    drop(t);
    let t = T::at(d);
    assert_eq!(t.a.s.p.bpm, 99.0);
    assert!((t.a.s.get(2, p::CUT) - 0.123).abs() < 1e-3);
}

/// Thousands of random presses, sticks, clicks and touches on every page must never crash or spoil the project.
#[test]
fn monkey() {
    for seed in 1..=6 {
        let mut t = T::new(&format!("monkey{seed}"));
        let mut r = Random::new(seed);
        let mut held = std::collections::HashSet::new();
        t.size = [(1280.0, 960.0), (1920.0, 1080.0)][seed as usize % 2];
        let keys = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Enter, Key::Escape, Key::Backspace, Key::Q, Key::E, Key::Num1, Key::Num2, Key::Tab, Key::R, Key::Z, Key::Space];
        for i in 0..4000 {
            let (x, y) = (r.float() * 1280.0, 60.0 + r.float() * 860.0);
            // no dialogs of the system, no folder windows, and the run must not end
            *t.a.answer.borrow_mut() = Some(t.a.s.paths.home.join("monkey.soundpad"));
            match r.below(14) {
                0 | 1 => t.drag((x, y), (x + r.range(-200, 200) as f32, y + r.range(-200, 200) as f32)),
                2 => t.click(x, y),
                3 => {
                    t.mouse(PointerButton::Secondary, true, x, y);
                    t.mouse(PointerButton::Secondary, false, x, y);
                }
                4 => {
                    let id = r.below(3) as u64;
                    let p = [TouchPhase::Start, TouchPhase::Move, TouchPhase::End, TouchPhase::Cancel][r.below(4) as usize];
                    t.touch(id, p, x, y);
                    if p == TouchPhase::End {
                        t.ev.push(Event::PointerGone);
                    }
                }
                5 => {
                    t.tx.send(Raw::Axis(r.below(4) as u8, r.float() * 2.0 - 1.0)).unwrap();
                    t.frames(3);
                    (0..4).for_each(|a| t.tx.send(Raw::Axis(a, 0.0)).unwrap());
                }
                6 => {
                    let delta = vec2(0.0, r.range(-3, 4) as f32);
                    t.ev.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta, phase: TouchPhase::Move, modifiers: Modifiers::NONE });
                    t.frame();
                }
                7 => t.key(keys[r.below(keys.len() as i32) as usize]),
                _ => {
                    let b = r.range(1, 17);
                    if held.remove(&b) {
                        t.up(b);
                    } else if r.below(4) == 0 {
                        held.insert(b);
                        t.down(b);
                    } else {
                        t.press(&[b]);
                    }
                }
            }
            t.a.quit = false;
            if i % 100 == 0 {
                // the first time round, values are rounded for the file
                let j = Project::parse(&t.a.s.p.json()).unwrap().json();
                let k = Project::parse(&j).unwrap().json();
                let at = j.bytes().zip(k.bytes()).position(|(a, b)| a != b).unwrap_or(0).saturating_sub(60);
                assert!(j == k, "seed {seed}, step {i}:\n{}\n{}", &j[at..(at + 160).min(j.len())], &k[at..(at + 160).min(k.len())]);
                for b in 0..BUSES {
                    assert!(t.a.s.p.v(b).iter().all(|v| v.is_finite()));
                }
            }
        }
        if let Some(b) = &t.a.s.busy {
            b.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        t.until("exports end", |t| t.a.s.busy.is_none());
    }
}
