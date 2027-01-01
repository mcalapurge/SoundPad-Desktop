//! Turns gamepad buttons, sticks and keys into actions. There are two button maps: one for moving around, one for play mode.
use crate::files::Prefs;
use eframe::egui::{self, Key};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Buttons of a gamepad. Numbers are stored in the settings.
pub type Btn = i32;
pub mod btn {
    pub const A: i32 = 1;
    pub const B: i32 = 2;
    pub const X: i32 = 3;
    pub const Y: i32 = 4;
    pub const L1: i32 = 5;
    pub const R1: i32 = 6;
    pub const L2: i32 = 7;
    pub const R2: i32 = 8;
    pub const L3: i32 = 9;
    pub const R3: i32 = 10;
    pub const START: i32 = 11;
    pub const SELECT: i32 = 12;
    pub const UP: i32 = 13;
    pub const DOWN: i32 = 14;
    pub const LEFT: i32 = 15;
    pub const RIGHT: i32 = 16;
}
/// What is printed on an Xbox-style pad, which the ROG Ally has.
pub fn label(c: Btn) -> &'static str {
    const N: [&str; 17] = ["none", "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3", "MENU", "VIEW", "D-UP", "D-DOWN", "D-LEFT", "D-RIGHT"];
    N.get(c as usize).copied().unwrap_or("?")
}

/// What a button can do while moving around the screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd)]
pub enum Act {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Alt,
    Fine,
    PageL,
    PageR,
    TrackL,
    TrackR,
    Play,
    Mode,
    Rec,
    Undo,
}
/// Action, name and usual button, in the order of the enum.
pub const ACTS: [(Act, &str, Btn); 16] = [
    (Act::Up, "Up", btn::UP),
    (Act::Down, "Down", btn::DOWN),
    (Act::Left, "Left", btn::LEFT),
    (Act::Right, "Right", btn::RIGHT),
    (Act::Ok, "Select / edit", btn::A),
    (Act::Back, "Back", btn::B),
    (Act::Alt, "Delete / reset", btn::X),
    (Act::Fine, "Fine / second", btn::Y),
    (Act::PageL, "Page left", btn::L1),
    (Act::PageR, "Page right", btn::R1),
    (Act::TrackL, "Track left", btn::L2),
    (Act::TrackR, "Track right", btn::R2),
    (Act::Play, "Play / stop", btn::START),
    (Act::Mode, "Play mode", btn::SELECT),
    (Act::Rec, "Record", btn::L3),
    (Act::Undo, "Undo", btn::R3),
];
/// Play mode: twelve pads, then octave down and up. The order follows the 4 x 4 grid from the bottom left.
pub const PLAY: [Btn; 14] =
    [btn::LEFT, btn::DOWN, btn::RIGHT, btn::UP, btn::Y, btn::B, btn::A, btn::X, btn::L1, btn::R1, btn::L2, btn::R2, btn::L3, btn::R3];
pub const PADS_ON: usize = 12;
/// Play mode on a keyboard: the 4 x 4 block at the left, pads from the bottom row up, like the grid on the screen.
pub const PAD_KEYS: [Key; 16] =
    [Key::Z, Key::X, Key::C, Key::V, Key::A, Key::S, Key::D, Key::F, Key::Q, Key::W, Key::E, Key::R, Key::Num1, Key::Num2, Key::Num3, Key::Num4];
const KEYS: [(Key, Act); 16] = [
    (Key::ArrowUp, Act::Up),
    (Key::ArrowDown, Act::Down),
    (Key::ArrowLeft, Act::Left),
    (Key::ArrowRight, Act::Right),
    (Key::Enter, Act::Ok),
    (Key::Escape, Act::Back),
    (Key::Backspace, Act::Alt),
    (Key::Delete, Act::Alt),
    (Key::Q, Act::PageL),
    (Key::E, Act::PageR),
    (Key::Num1, Act::TrackL),
    (Key::Num2, Act::TrackR),
    (Key::Space, Act::Play),
    (Key::Tab, Act::Mode),
    (Key::R, Act::Rec),
    (Key::Z, Act::Undo),
];

/// What happens next; the screen takes these one at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Act(Act, bool, bool),
    Pad(usize, bool),
    Octave(i32),
    /// A button while [`Input::capture`] is set.
    Caught(Btn),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Src {
    Btn(Btn),
    Key(Key),
    Stick(Act),
}
/// From the gamepad thread.
#[derive(Clone, Copy, Debug)]
pub enum Raw {
    Btn(Btn, bool),
    Axis(u8, f32),
    Gone,
    /// Another gamepad takes over: whatever the old one held is let go.
    Switch,
    Name(bool),
}
/// Steam adds a gamepad of its own that repeats the real one; using both would double every press.
#[derive(Default)]
pub struct Source {
    steam: bool,
}
impl Source {
    /// Whether to listen to an event of a gamepad, and whether that means switching to another one.
    pub fn hear(&mut self, from_steam: bool, steam_is_there: bool) -> (bool, bool) {
        let switch = std::mem::replace(&mut self.steam, steam_is_there) != steam_is_there;
        (from_steam || !steam_is_there, switch)
    }
}

pub struct Input {
    nav: [Btn; 16],
    play: [Btn; 14],
    /// The next button goes to whoever asked for it instead of doing its job.
    pub capture: bool,
    pub last_btn: Btn,
    pub last_at: u64,
    /// A gamepad is connected.
    pub pad: bool,
    /// Right stick, -1..1.
    pub turn: f32,
    axes: [f32; 4],
    sticks: HashSet<Act>,
    held: HashMap<Src, Ev>,
    dir: Option<(Src, Act)>,
    next: u64,
    since: u64,
    rx: Option<Receiver<Raw>>,
    now: u64,
}
impl Input {
    pub fn new(prefs: &Prefs) -> Input {
        Input {
            nav: std::array::from_fn(|i| prefs.int(&format!("nav{i}"), ACTS[i].2)),
            play: std::array::from_fn(|i| prefs.int(&format!("play{i}"), PLAY[i])),
            capture: false,
            last_btn: 0,
            last_at: 0,
            pad: false,
            turn: 0.0,
            axes: [0.0; 4],
            sticks: HashSet::new(),
            held: HashMap::new(),
            dir: None,
            next: 0,
            since: 0,
            rx: None,
            now: 0,
        }
    }
    pub fn nav_btn(&self, i: usize) -> Btn {
        self.nav[i]
    }
    pub fn play_btn(&self, i: usize) -> Btn {
        self.play[i]
    }
    /// Gives a job a new button. Whichever job had that button gets the old one, so nothing is ever left without a button.
    pub fn map(&mut self, prefs: &mut Prefs, play: bool, i: usize, c: Btn) {
        let (m, name): (&mut [Btn], _) = if play { (&mut self.play, "play") } else { (&mut self.nav, "nav") };
        if let Some(j) = m.iter().position(|x| *x == c) {
            m[j] = m[i];
        }
        m[i] = c;
        prefs.set_many(m.iter().enumerate().map(|(k, c)| (format!("{name}{k}"), *c)));
    }
    pub fn defaults(&mut self, prefs: &mut Prefs) {
        self.nav = ACTS.map(|a| a.2);
        self.play = PLAY;
        prefs.set_many(self.nav.iter().enumerate().map(|(k, c)| (format!("nav{k}"), *c)).chain(self.play.iter().enumerate().map(|(k, c)| (format!("play{k}"), *c))));
    }

    /// Where a gamepad reports what it does.
    pub fn line(&mut self) -> Sender<Raw> {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        tx
    }
    /// Reads gamepads on a thread of its own and wakes the screen when something happens.
    pub fn listen(&mut self, ctx: egui::Context) {
        let tx = self.line();
        std::thread::spawn(move || {
            use gilrs::{Axis, Button, EventType, Gilrs};
            let mut g = match Gilrs::new() {
                Ok(g) => g,
                Err(e) => return eprintln!("Gamepads cannot be used: {e}"),
            };
            let code = |b: Button| {
                Some(match b {
                    Button::South => btn::A,
                    Button::East => btn::B,
                    Button::West => btn::X,
                    Button::North => btn::Y,
                    Button::LeftTrigger => btn::L1,
                    Button::RightTrigger => btn::R1,
                    Button::LeftTrigger2 => btn::L2,
                    Button::RightTrigger2 => btn::R2,
                    Button::LeftThumb => btn::L3,
                    Button::RightThumb => btn::R3,
                    Button::Start => btn::START,
                    Button::Select => btn::SELECT,
                    Button::DPadUp => btn::UP,
                    Button::DPadDown => btn::DOWN,
                    Button::DPadLeft => btn::LEFT,
                    Button::DPadRight => btn::RIGHT,
                    _ => return None,
                })
            };
            let mut source = Source::default();
            let steam = |g: &gilrs::Gamepad| (g.vendor_id(), g.product_id()) == (Some(0x28de), Some(0x11ff));
            let _ = tx.send(Raw::Name(g.gamepads().next().is_some()));
            loop {
                let Some(e) = g.next_event_blocking(Some(Duration::from_secs(1))) else {
                    // the screen has gone when nobody takes these any more
                    if tx.send(Raw::Name(g.gamepads().next().is_some())).is_err() {
                        return;
                    }
                    continue;
                };
                let (hear, switch) = source.hear(steam(&g.gamepad(e.id)), g.gamepads().any(|(_, p)| steam(&p)));
                if switch && tx.send(Raw::Switch).is_err() {
                    return;
                }
                if !hear {
                    continue;
                }
                let r = match e.event {
                    EventType::ButtonPressed(b, _) => code(b).map(|c| Raw::Btn(c, true)),
                    EventType::ButtonReleased(b, _) => code(b).map(|c| Raw::Btn(c, false)),
                    EventType::AxisChanged(a, v, _) => [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY].iter().position(|x| *x == a).map(|i| Raw::Axis(i as u8, v)),
                    EventType::Disconnected => Some(Raw::Gone),
                    EventType::Connected => Some(Raw::Name(true)),
                    _ => None,
                };
                if let Some(r) = r {
                    if tx.send(r).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
    }
    /// Takes what the gamepad did. In the background it is thrown away, so that a game does not play notes here.
    pub fn poll(&mut self, front: bool, playing: impl Fn() -> bool, out: &mut Vec<Ev>) {
        let Some(rx) = self.rx.take() else { return };
        while let Ok(r) = rx.try_recv() {
            if front || matches!(r, Raw::Name(_) | Raw::Gone | Raw::Switch) {
                self.raw(r, playing(), out);
            }
        }
        self.rx = Some(rx);
    }
    pub fn raw(&mut self, r: Raw, playing: bool, out: &mut Vec<Ev>) {
        match r {
            Raw::Btn(c, true) => {
                self.pad = true;
                self.press(c, playing, out)
            }
            Raw::Btn(c, false) => self.release(Src::Btn(c), out),
            Raw::Axis(i, v) => {
                self.axes[i as usize] = v;
                let [x, y, rx, ry] = self.axes;
                let h = x.abs() > y.abs();
                for (a, q) in [(Act::Left, if h { -x } else { 0.0 }), (Act::Right, if h { x } else { 0.0 }), (Act::Up, if h { 0.0 } else { y }), (Act::Down, if h { 0.0 } else { -y })] {
                    let was = self.sticks.contains(&a);
                    let on = if was { q > 0.35 } else { q > 0.6 };
                    if on && !was {
                        self.sticks.insert(a);
                        self.begin(Src::Stick(a), a, out);
                    } else if was && !on {
                        self.sticks.remove(&a);
                        self.release(Src::Stick(a), out);
                    }
                }
                let r = if rx.abs() > ry.abs() { rx } else { ry };
                self.turn = if r.abs() < 0.15 { 0.0 } else { r };
            }
            Raw::Gone => {
                self.let_go(false, out);
                self.pad = false;
            }
            Raw::Switch => self.let_go(false, out),
            Raw::Name(on) => self.pad = on,
        }
    }
    fn press(&mut self, c: Btn, playing: bool, out: &mut Vec<Ev>) {
        self.last_btn = c;
        self.last_at = self.now;
        if std::mem::take(&mut self.capture) {
            return out.push(Ev::Caught(c));
        }
        if self.held.contains_key(&Src::Btn(c)) {
            return;
        }
        if playing && let Some(i) = self.play.iter().position(|x| *x == c) {
            let e = if i < PADS_ON { Ev::Pad(i, true) } else { Ev::Octave(if i == PADS_ON { -1 } else { 1 }) };
            self.held.insert(Src::Btn(c), e);
            return out.push(e);
        }
        if let Some(i) = self.nav.iter().position(|x| *x == c) {
            self.begin(Src::Btn(c), ACTS[i].0, out);
        }
    }
    fn begin(&mut self, s: Src, a: Act, out: &mut Vec<Ev>) {
        self.held.insert(s, Ev::Act(a, true, false));
        if a <= Act::Right {
            self.dir = Some((s, a));
            self.since = self.now;
            self.next = self.now + 320;
        }
        out.push(Ev::Act(a, true, false));
    }
    fn release(&mut self, s: Src, out: &mut Vec<Ev>) {
        let Some(was) = self.held.remove(&s) else { return };
        // a key and a button can hold the same thing; it ends with the last of them
        let last = !self.held.values().any(|e| *e == was);
        match was {
            Ev::Pad(i, _) if last => out.push(Ev::Pad(i, false)),
            Ev::Act(a, ..) => {
                if self.dir.is_some_and(|d| d.0 == s) {
                    // a direction that is still held goes on
                    self.dir = self.held.iter().find_map(|(s, e)| match e {
                        Ev::Act(a, ..) if *a <= Act::Right => Some((*s, *a)),
                        _ => None,
                    });
                    self.since = self.now;
                    self.next = self.now + 320;
                }
                if last {
                    out.push(Ev::Act(a, false, false));
                }
            }
            _ => {}
        }
    }
    /// A key of a keyboard, without Ctrl or Cmd.
    pub fn key(&mut self, k: Key, down: bool, playing: bool, out: &mut Vec<Ev>) {
        let s = Src::Key(k);
        if !down {
            return self.release(s, out);
        }
        if self.held.contains_key(&s) {
            return;
        }
        if playing {
            let e = match (PAD_KEYS.iter().position(|x| *x == k), k) {
                (Some(i), _) => Some(Ev::Pad(i, true)),
                (_, Key::Minus) => Some(Ev::Octave(-1)),
                (_, Key::Equals | Key::Plus) => Some(Ev::Octave(1)),
                _ => None,
            };
            if let Some(e) = e {
                self.held.insert(s, e);
                return out.push(e);
            }
        }
        if let Some((_, a)) = KEYS.iter().find(|x| x.0 == k) {
            self.begin(s, *a, out);
        }
    }
    /// Repeats a held direction, faster the longer it is held.
    pub fn frame(&mut self, now: u64, out: &mut Vec<Ev>) {
        self.now = now;
        if let Some((_, a)) = self.dir
            && now >= self.next
        {
            self.next = now + [30, 55, 95][(now - self.since < 2000) as usize + (now - self.since < 900) as usize];
            out.push(Ev::Act(a, true, true));
        }
    }
    pub fn holding(&self) -> bool {
        self.dir.is_some() || self.turn != 0.0
    }
    /// Lets go of everything.
    pub fn clear(&mut self, out: &mut Vec<Ev>) {
        self.let_go(true, out);
    }
    /// When only the gamepad goes away, keys of the keyboard stay held.
    fn let_go(&mut self, keys: bool, out: &mut Vec<Ev>) {
        let all: Vec<Src> = self.held.keys().filter(|s| keys || !matches!(s, Src::Key(_))).copied().collect();
        all.into_iter().for_each(|s| self.release(s, out));
        self.sticks.clear();
        self.axes = [0.0; 4];
        self.turn = 0.0;
    }
}
