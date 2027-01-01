//! The ten pages. Each has its own state; the controls are laid out anew whenever something changes.
mod clips;
mod fx;
mod ideas;
mod mixer;
pub mod notes;
mod pads;
pub mod setup;
mod song;
mod sound;
mod tape;

use crate::gfx::Gfx;
use crate::input::Act;
use crate::ui::{App, C, Ctl};
use std::rc::Rc;

pub const PAGES: usize = 10;
pub const NAMES: [&str; PAGES] = ["CLIPS", "SONG", "NOTES", "PADS", "SOUND", "FX", "MIXER", "TAPE", "IDEAS", "SETUP"];
/// 0 = no track row, 1 = the eight tracks, 2 = tracks, returns and master.
pub const TRACK_ROW: [u8; PAGES] = [0, 0, 1, 1, 1, 2, 0, 0, 1, 0];

#[derive(Default)]
pub struct State {
    clips: clips::State,
    song: song::State,
    pub notes: notes::State,
    sound: sound::State,
    tape: tape::State,
    ideas: ideas::State,
    setup: setup::State,
}

/// Collects the controls of a page.
#[derive(Default)]
struct Out(Vec<C>);
impl Out {
    fn add(&mut self, c: impl Ctl + 'static) {
        self.0.push(Rc::new(c));
    }
}

pub(super) fn build(a: &mut App) -> Vec<C> {
    let mut o = Out::default();
    match a.at {
        0 => clips::build(a, &mut o),
        1 => song::build(a, &mut o),
        2 => notes::build(a, &mut o),
        3 => pads::build(a, &mut o),
        4 => sound::build(a, &mut o),
        5 => fx::build(a, &mut o),
        6 => mixer::build(a, &mut o),
        7 => tape::build(a, &mut o),
        8 => ideas::build(a, &mut o),
        _ => setup::build(a, &mut o),
    }
    o.0
}
/// Drawn under the controls.
pub fn back(a: &mut App, g: &Gfx) {
    match a.at {
        0 => clips::back(a, g),
        1 => {}
        2 => notes::back(a),
        3 => pads::back(a, g),
        4 => sound::back(a, g),
        5 => fx::back(a, g),
        6 => mixer::back(a, g),
        7 => tape::back(a, g),
        8 => ideas::back(a, g),
        _ => setup::back(a, g),
    }
}
pub fn over(a: &mut App) {
    if a.at == 8 {
        ideas::over(a);
    }
}
pub fn enter(a: &mut App) {
    match a.at {
        1 => song::enter(a),
        2 => a.focus[2] = "roll".into(),
        7 => a.s.watch_master(true),
        8 => ideas::enter(a),
        _ => {}
    }
}
pub fn leave(a: &mut App) {
    match a.at {
        7 => tape::leave(a),
        8 => ideas::leave(a),
        9 => setup::cancel(a),
        _ => {}
    }
}
/// Buttons that mean something special on a page; true when used.
pub fn act(a: &mut App, x: Act, down: bool) -> bool {
    a.at == 0 && down && clips::act(a, x)
}
/// Opens the menu of the chosen control, if it has one.
pub fn options(a: &mut App) -> bool {
    a.at == 0 && clips::options(a)
}
/// Inside the big editors a right click removes what is under it.
pub fn right_click(a: &mut App, x: f32, y: f32) {
    match a.at {
        1 => song::remove_at(a, x, y),
        2 => notes::remove_at(a, x, y),
        _ => {}
    }
}
