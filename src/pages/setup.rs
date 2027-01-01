//! Projects, export, buttons and options.
use super::Out;
use crate::engine::{PPQ, STEP};
use crate::files::{self, BUNDLE};
use crate::gfx::*;
use crate::input::{ACTS, Btn, PLAY, label as btn_label};
use crate::params::round;
use crate::ui::*;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct State {
    tab: usize,
    /// The job that waits for a button: play mode or not, and which.
    wait: Option<(bool, usize)>,
}

/// Offers to save first when the open project has changes, then goes on.
pub fn keep(a: &mut App, f: impl FnOnce(&mut App) + 'static) {
    if !a.s.changed {
        return f(a);
    }
    a.choose("The open project has unsaved changes", &["Save first", "Go on without saving", "Cancel"], None, |a, i| match i {
        0 => save(a, f),
        1 => f(a),
        _ => {}
    });
}
pub fn save(a: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let n = a.s.p.name.clone();
    if n == "Untitled" || !a.s.exists(&n) {
        return save_as(a, then);
    }
    a.s.save_as(&n);
    then(a);
}
fn save_as(a: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let now = a.s.p.name.clone();
    a.ask_text("Name of the project", &now.clone(), move |a, n| {
        if a.s.exists(&n) && n != now {
            return a.ask(format!("{n} exists already. Replace it?"), "Replace", move |a| {
                a.s.save_as(&n);
                then(a);
            });
        }
        a.s.save_as(&n);
        then(a);
    });
}
/// A button was pressed for the job that waits for one.
pub fn caught(a: &mut App, c: Btn) {
    if let Some((play, i)) = a.pages.setup.wait.take() {
        a.input.map(&mut a.s.prefs, play, i, c);
        a.s.say(format!("Now on {}", btn_label(c)));
        a.relayout();
    }
}
pub fn cancel(a: &mut App) {
    a.pages.setup.wait = None;
    a.input.capture = false;
}
fn show_folder(a: &mut App) {
    let dir = a.s.paths.music.clone();
    let cmd = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    if !a.reveal || a.gaming || std::fs::create_dir_all(&dir).is_err() || std::process::Command::new(cmd).arg(&dir).spawn().is_err() {
        a.s.say(format!("The folder is {}", dir.display()));
    }
}

/// A job and the button it is on.
struct Job {
    at: At,
    name: String,
    play: bool,
    i: usize,
}
impl Ctl for Job {
    fn at(&self) -> &At {
        &self.at
    }
    fn draw(&self, g: &Gfx, a: &mut App, focus: bool) {
        let At { x, y, w, h, .. } = self.at;
        let on = a.pages.setup.wait == Some((self.play, self.i));
        let c = if self.play { a.input.play_btn(self.i) } else { a.input.nav_btn(self.i) };
        let lit = c == a.input.last_btn && a.s.now() - a.input.last_at < 400;
        g.rbox(x, y, w, h, if on { ink::GREEN } else if lit { ink::LINE } else { ink::RAISED });
        g.text(&self.name, x + 14.0, self.at.cy(), 21.0, if on { ink::DARK } else { ink::TEXT }).max(w - 120.0);
        g.text(if on { "press..." } else { btn_label(c) }, x + w - 14.0, self.at.cy(), 22.0, if on { ink::DARK } else { ink::ORANGE }).right().bold();
        self.at.ring(g, a, focus, 6.0);
    }
    fn press(&self, a: &mut App) {
        a.pages.setup.wait = Some((self.play, self.i));
        a.input.capture = true;
        a.s.say("Press the gamepad button for it now");
    }
    fn hints(&self, _: &App) -> String {
        "A, then press the button that should do this. Two jobs simply trade places".into()
    }
}

pub(super) fn build(a: &mut App, o: &mut Out) {
    for (i, n) in ["Project", "Buttons", "Options"].iter().enumerate() {
        o.add(
            label(At::new(format!("tab{i}"), 8.0 + i as f32 * 250.0, 142.0, 242.0, 56.0), n, move |a| {
                a.pages.setup.tab = i;
                cancel(a);
                a.relayout();
            })
            .on(ink::ORANGE, move |a| a.pages.setup.tab == i),
        );
    }
    o.add(label(At::new("quit", 1030.0, 142.0, 242.0, 56.0), "Quit SoundPad", |a| a.quit = true));
    match a.pages.setup.tab {
        0 => project(a, o),
        1 => {
            let place = |x: f32, i: usize| (x + (i % 2) as f32 * 310.0, 256.0 + (i / 2) as f32 * 70.0);
            for (i, (_, n, _)) in ACTS.iter().enumerate() {
                let (x, y) = place(20.0, i);
                o.add(Job { at: At::new(format!("nav{i}"), x, y, 302.0, 62.0), name: n.to_string(), play: false, i });
            }
            for i in 0..PLAY.len() {
                let (x, y) = place(652.0, i);
                let name = match i {
                    12 => "Octave -".into(),
                    13 => "Octave +".into(),
                    _ => format!("Pad {}", i + 1),
                };
                o.add(Job { at: At::new(format!("play{i}"), x, y, 302.0, 62.0), name, play: true, i });
            }
            o.add(label(At::new("usual", 20.0, 838.0, 612.0, 60.0), "Back to the usual buttons", |a| a.ask("Put every button back?", "Put back", |a| a.input.defaults(&mut a.s.prefs))));
        }
        _ => {
            let on = |a: &App| a.s.count_in();
            o.add(
                button(At::new("count", 24.0, 280.0, 600.0, 66.0), move |a| format!("Count-in before recording: {}", if on(a) { "on" } else { "off" }), move |a| {
                    let v = !on(a);
                    a.s.prefs.set("countIn", v);
                })
                .on(ink::ORANGE, on),
            );
            const Q: [i32; 4] = [0, STEP / 2, STEP, PPQ / 2];
            let at = |a: &App| Q.iter().position(|q| *q == a.s.rec_snap()).unwrap_or(0);
            o.add(field(At::new("rq", 24.0, 356.0, 600.0, 66.0), "Recorded notes snap to", move |a| ["as played", "1/32", "1/16", "1/8"][at(a)].into(), move |a, d| {
                let v = Q[(at(a) as i32 + round(d)).clamp(0, 3) as usize];
                a.s.prefs.set("recSnap", v);
            }));
            o.add(field(At::new("vel", 24.0, 432.0, 600.0, 66.0), "Velocity of buttons", |a| a.s.velocity().to_string(), |a, d| a.s.set_velocity(a.s.velocity() + round(d) * 5)));
            o.add(label(At::new("panic", 24.0, 508.0, 600.0, 66.0), "All sound off", |a| a.s.panic()));
            o.add(label(At::new("full", 24.0, 584.0, 600.0, 66.0), "Full screen on / off  (F11)", |a| a.full = Some(true)));
        }
    }
}
fn project(a: &mut App, o: &mut Out) {
    let all: [(&str, &str, fn(&mut App)); 8] = [
        ("save", "Save", |a| save(a, |_| {})),
        ("saveas", "Save as...", |a| save_as(a, |_| {})),
        ("open", "Open...", |a| {
            let l = a.s.projects();
            if l.is_empty() {
                return a.s.say("Nothing saved yet");
            }
            keep(a, move |a| {
                let now = l.iter().position(|n| *n == a.s.p.name);
                a.menu("Open", l.clone(), now, move |a, i| a.s.load(&l[i]));
            });
        }),
        ("del", "Delete...", |a| {
            let l = a.s.projects();
            if l.is_empty() {
                return a.s.say("Nothing saved yet");
            }
            a.menu("Delete which project?", l.clone(), None, move |a, k| {
                let n = l[k].clone();
                a.ask(format!("Delete {n} for good?"), "Delete", move |a| a.s.delete(&n));
            });
        }),
        ("new", "New, empty", |a| keep(a, |a| a.s.fresh(false))),
        ("demo", "Demo project", |a| keep(a, |a| a.s.fresh(true))),
        ("fopen", "Open a file...", |a| {
            keep(a, |a| {
                if let Some(f) = a.file_to_open("Open a SoundPad file", "SoundPad project", &[BUNDLE, "json"]) {
                    a.s.open_bundle(&f);
                }
            })
        }),
        ("fsave", "Save to a file...", |a| {
            let n = format!("{}.{BUNDLE}", files::clean(&a.s.p.name, 40, "Untitled"));
            if let Some(f) = a.file_to_save("Save a SoundPad file", &n, "SoundPad project", &[BUNDLE]) {
                a.s.save_bundle(&f);
            }
        }),
    ];
    for (i, (k, l, f)) in all.into_iter().enumerate() {
        o.add(label(At::new(k, 24.0 + (i % 2) as f32 * 300.0, 290.0 + (i / 2) as f32 * 84.0, 288.0, 72.0), l, f).size(24.0));
    }
    let wide = |k: &str, i: usize, l: &str, f: fn(&mut App)| label(At::new(k, 660.0, 290.0 + i as f32 * 84.0, 590.0, 72.0), l, f).size(24.0);
    o.add(wide("wav", 0, "Export WAV", |a| a.s.export(false)));
    o.add(wide("stems", 1, "Export WAV + one file per track", |a| a.s.export(true)));
    o.add(wide("folder", 2, "Show the exported files", show_folder));
    if a.s.busy.is_some() {
        let stop = |a: &mut App| {
            if let Some(b) = &a.s.busy {
                b.cancelled.store(true, Relaxed);
            }
        };
        o.add(wide("stopx", 3, "Cancel export", stop).on(ink::RED, |_| true));
    }
}
pub fn back(a: &mut App, g: &Gfx) {
    match a.pages.setup.tab {
        0 => {
            g.panel(8.0, 210.0, 630.0, 424.0, "", ink::ORANGE);
            g.text(format!("{}{}", a.s.p.name, if a.s.changed { "  (not saved)" } else { "" }), 28.0, 250.0, 28.0, ink::TEXT).bold().max(590.0);
            g.panel(644.0, 210.0, 628.0, 424.0, "", ink::ORANGE);
            g.text("Export", 664.0, 250.0, 28.0, ink::TEXT).bold();
            g.text("24-bit, 48 kHz, to Music / SoundPad", 1252.0, 250.0, 20.0, ink::DIM).right();
            g.panel(8.0, 644.0, 1264.0, 266.0, "", ink::ORANGE);
            let lines = [
                "The open project is kept when you close the app, saved or not.",
                "To move a project to or from an Android device, save it to a file there and open that file here. Samples come along.",
                "Export takes the song timeline. If it is empty, it takes the clips that are playing now.",
                "Files per track leave out the master effects, so they can be mixed again elsewhere.",
                "Your own samples: drop a file on the window, or PADS or SOUND on a drum track, then Load sample.",
            ];
            for (i, t) in lines.iter().enumerate() {
                g.text(t, 32.0, 682.0 + i as f32 * 44.0, 22.0, ink::DIM).max(1216.0);
            }
        }
        1 => {
            g.panel(8.0, 208.0, 630.0, 704.0, "", ink::ORANGE);
            g.text("Moving around", 28.0, 232.0, 23.0, ink::TEXT).bold();
            g.panel(642.0, 208.0, 630.0, 704.0, "", ink::ORANGE);
            g.text("Play mode", 662.0, 232.0, 23.0, ink::TEXT).bold();
            let on = if a.input.pad { format!("Gamepad connected. Last pressed:  {}", btn_label(a.input.last_btn)) } else { "No gamepad connected".into() };
            for (i, t) in [on.as_str(), "Left stick moves, right stick turns the chosen knob.", "Keyboard:  arrows, Enter, Esc, Backspace, Shift = fine, Q E  page,", "1 2  track, Space  play, Tab  play mode, R  record, Ctrl/Cmd + Z  undo"].iter().enumerate() {
                g.text(t, 662.0, 774.0 + i as f32 * 36.0, 20.0, ink::DIM).max(600.0);
            }
        }
        _ => {
            g.panel(8.0, 210.0, 632.0, 700.0, "Playing and recording", ink::ORANGE);
            g.panel(646.0, 210.0, 626.0, 700.0, "Engine", ink::ORANGE);
            let l = &a.s.live;
            let rows = [
                ("Sound", "48 kHz, stereo, 32-bit float inside".to_string()),
                ("Output", if a.s.out.about.is_empty() { "none".into() } else { a.s.out.about.clone() }),
                ("Load", format!("{}%", round(l.load * 100.0))),
                ("Voices", l.voices.to_string()),
                ("Dropouts", l.dropouts.to_string()),
                ("Version", env!("CARGO_PKG_VERSION").into()),
            ];
            for (i, (n, v)) in rows.iter().enumerate() {
                let y = 290.0 + i as f32 * 46.0;
                g.text(n, 670.0, y, 22.0, ink::DIM);
                g.text(v, 1250.0, y, 22.0, ink::TEXT).right().bold().max(460.0);
            }
        }
    }
}
