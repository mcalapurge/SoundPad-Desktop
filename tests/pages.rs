//! Everything the pages offer: each menu entry, field and question does what it says.
mod common;
use common::{T, home};
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use soundpad::engine::{BAR, BUSES, MASTER, PPQ, SCENES, STEP, TRACKS, p};
use soundpad::files::{self, Pcm};
use soundpad::input::{Raw, btn};
use soundpad::model::{Clip, Note};
use soundpad::params;
use soundpad::theory;
use std::sync::{Arc, atomic::Ordering::Relaxed};

fn tune() -> Clip {
    let mut c = Clip::new(BAR * 2, vec![]);
    for (i, n) in [69, 72, 76, 81].into_iter().enumerate() {
        c.notes.push(Note::new(i as i32 * PPQ + 5, STEP, n, 90));
    }
    c
}
/// An empty project with one synth clip on the Notes page.
fn notes(name: &str) -> T {
    let mut t = T::new(name);
    t.a.s.fresh(false);
    t.open(4, 0, "NOTES");
    assert!(!t.a.s.t().drum());
    t.a.s.put_clip(4, 0, Some(tune()));
    t.a.relayout();
    t.frame();
    t
}
fn tool(t: &mut T, what: &str) {
    t.tap("tools");
    t.pick(what);
}
fn starts(t: &T) -> Vec<i32> {
    t.notes().iter().map(|n| n.start).collect()
}
fn pitches(t: &T) -> Vec<i32> {
    t.notes().iter().map(|n| n.pitch).collect()
}

// ---- notes ----
#[test]
fn tools_change_the_notes() {
    let mut t = notes("tools");
    tool(&mut t, "Quantise");
    assert_eq!(starts(&t), [0, PPQ, PPQ * 2, PPQ * 3]);
    tool(&mut t, "Octave up");
    assert_eq!(pitches(&t), [81, 84, 88, 93]);
    tool(&mut t, "Octave down");
    tool(&mut t, "Scale step up");
    assert_eq!(pitches(&t), [71, 74, 77, 83]);
    tool(&mut t, "Scale step down");
    assert_eq!(pitches(&t), [69, 72, 76, 81]);
    tool(&mut t, "Legato");
    assert_eq!(t.notes().iter().map(|n| n.len).collect::<Vec<_>>(), [PPQ, PPQ, PPQ, BAR * 2 - PPQ * 3]);
    tool(&mut t, "Reverse");
    assert_eq!(starts(&t), [BAR * 2 - PPQ, BAR * 2 - PPQ * 2, BAR * 2 - PPQ * 3, 0]);
    tool(&mut t, "Half speed");
    assert_eq!((t.a.s.clip().unwrap().len, starts(&t)[0]), (BAR * 4, BAR * 4 - PPQ * 2));
    tool(&mut t, "Double speed");
    assert_eq!((t.a.s.clip().unwrap().len, starts(&t)[0]), (BAR * 2, BAR * 2 - PPQ));
    tool(&mut t, "Double length");
    assert_eq!((t.a.s.clip().unwrap().len, t.notes().len()), (BAR * 4, 8));
    tool(&mut t, "Humanise");
    assert!(t.notes().iter().all(|n| (1..=127).contains(&n.vel) && (0..BAR * 4).contains(&n.start)));
    t.a.s.clip_mut().unwrap().lane(p::CUT)[0] = 0.5;
    tool(&mut t, "Clear automation");
    assert!(t.a.s.clip().unwrap().lanes.is_empty());
    tool(&mut t, "Clear notes");
    assert!(t.notes().is_empty());
    t.a.s.undo();
    assert_eq!(t.notes().len(), 8);
}

#[test]
fn clips_stay_between_one_and_sixteen_bars() {
    let mut t = notes("bars");
    for what in ["Double length", "Half speed"] {
        for _ in 0..6 {
            tool(&mut t, what);
        }
        assert_eq!(t.a.s.clip().unwrap().len, BAR * 16, "{what}");
    }
    for _ in 0..7 {
        tool(&mut t, "Double speed");
    }
    let c = t.a.s.clip().unwrap();
    assert_eq!(c.len, BAR);
    assert!(c.notes.iter().all(|n| n.start < BAR && n.len > 0));
}

#[test]
fn suggestions_add_notes_of_the_scale() {
    let mut t = notes("suggest");
    for _ in 0..5 {
        tool(&mut t, "Add suggested note");
    }
    assert!(t.a.pages.notes.cur > 0);
    let (root, sc) = (t.a.s.p.root, t.a.s.p.sc());
    assert!(pitches(&t).iter().all(|p| theory::in_scale(*p, root, sc)));
    t.tap("suggest");
    t.tap("suggest");
    t.frames(2);
}

#[test]
fn a_finger_can_erase() {
    let mut t = notes("erase");
    tool(&mut t, "Quantise");
    tool(&mut t, "Erase with touch");
    let n = t.notes().len();
    t.drag((95.0, 300.0), (1200.0, 300.0));
    for row in 0..16 {
        let y = 300.0 + row as f32 * 32.0;
        t.drag((95.0, y), (1200.0, y));
    }
    assert!(t.notes().len() < n, "{n} notes are still there");
    tool(&mut t, "Draw with touch");
    t.click(900.0, 500.0);
    assert!(!t.notes().is_empty());
}

#[test]
fn fields_of_the_notes_page() {
    let mut t = notes("fields");
    t.tap("clip");
    t.pick("Scene 3");
    assert_eq!(t.a.s.slot[4], 2);
    assert!(t.a.s.clip().is_none());
    tool(&mut t, "Quantise"); // nothing to change, nothing breaks
    t.tap("clip");
    t.pick("Scene 1");
    t.tap("snap");
    t.pick("1/4");
    tool(&mut t, "Quantise");
    assert!(starts(&t).iter().all(|s| s % PPQ == 0));
    t.tap("stamp");
    t.pick("Triad");
    let n = t.notes().len();
    t.a.pages.notes.cur = BAR;
    t.tap("roll"); // goes into the grid
    t.press(&[btn::A]);
    assert_eq!(t.notes().len(), n + 3, "a chord at once");
    for k in ["len", "zoom", "snap", "stamp", "lane", "clip"] {
        for v in [1.0, -1.0] {
            t.focus(k);
            t.stick(v);
        }
    }
    assert!(t.a.s.clip().is_none_or(|c| (BAR..=BAR * 16).contains(&c.len)));
}

#[test]
fn automation_is_drawn_with_mouse_and_stick() {
    let mut t = notes("lane");
    t.tap("lane");
    let what = params::title(4, p::CUT, &t.a.s.t().v);
    t.pick(&what);
    t.drag((120.0, 820.0), (1200.0, 890.0));
    let l: Vec<f32> = t.a.s.clip().unwrap().lanes[&p::CUT].iter().copied().filter(|v| !v.is_nan()).collect();
    assert!(l.len() > 5 && l[0] > l[l.len() - 1], "falls from left to right: {l:?}");
    t.tap("lane");
    t.pick("Velocity");
    tool(&mut t, "Quantise");
    t.click(94.0, 890.0);
    assert!(t.notes().iter().any(|n| n.vel < 60));
}

#[test]
fn rows_of_steps_are_filled() {
    let mut t = T::new("fill");
    t.a.s.fresh(false);
    t.open(0, 0, "NOTES");
    assert!(t.a.s.t().drum());
    for (what, n) in [("Every beat", 4), ("Every 1/8", 8), ("Every 1/16", 16), ("Off-beats", 4), ("Beats 2 and 4", 2), ("Clear row", 0)] {
        t.tap("fill");
        t.pick(what);
        assert_eq!(t.notes().len(), n, "{what}");
    }
    t.focus("len");
    t.stick(1.0);
    t.focus("page");
    t.stick(1.0);
    assert!(t.a.pages.notes.cur >= BAR);
    t.focus("vel");
    t.stick(-1.0);
    assert!(t.a.s.velocity() < 100);
    for what in ["Add suggested note", "Octave up", "Reverse", "Legato", "Humanise"] {
        tool(&mut t, what);
    }
    t.tap("erase");
    assert_eq!(soundpad::pages::NAMES[t.a.at], "IDEAS");
}

// ---- clips ----
#[test]
fn the_menu_of_a_clip() {
    let mut t = notes("clips");
    t.a.goto("CLIPS");
    t.a.relayout();
    let menu = |t: &mut T, s: usize, what: &str| {
        t.focus(&format!("c4.{s}"));
        assert!(soundpad::pages::options(&mut t.a));
        t.pick(what);
    };
    menu(&mut t, 0, "Copy");
    menu(&mut t, 2, "Paste");
    assert_eq!(t.a.s.p.tracks[4].clips[2].as_ref().unwrap().notes.len(), 4);
    menu(&mut t, 0, "Duplicate below");
    assert!(t.a.s.p.tracks[4].clips[1].is_some());
    menu(&mut t, 1, "Double length");
    assert_eq!(t.a.s.p.tracks[4].clips[1].as_ref().unwrap().len, BAR * 4);
    menu(&mut t, 0, "Paste over");
    menu(&mut t, 1, "Delete");
    assert!(t.a.s.p.tracks[4].clips[1].is_none());
    menu(&mut t, 1, "New clip");
    assert!(t.a.s.p.tracks[4].clips[1].is_some());
    assert_eq!(soundpad::pages::NAMES[t.a.at], "NOTES");
    t.a.goto("CLIPS");
    menu(&mut t, 0, "Edit notes");
    assert_eq!(soundpad::pages::NAMES[t.a.at], "NOTES");
}

#[test]
fn buttons_below_the_clips() {
    let mut t = notes("below");
    t.a.goto("CLIPS");
    t.a.relayout();
    t.tap("paste");
    assert_eq!(t.a.s.message, "Copy a clip first");
    t.tap("copy");
    for s in 1..SCENES {
        t.tap("dup");
        assert_eq!(t.a.s.slot[4], s);
    }
    t.tap("dup");
    assert_eq!(t.a.s.message, "No empty place below");
    t.tap("del");
    assert!(t.a.s.clip().is_none());
    t.tap("del");
    t.tap("dup");
    t.tap("copy");
    assert_eq!(t.a.s.message, "This place is empty");
    t.tap("song");
    assert!(t.a.s.message.ends_with("is empty"));
    t.a.s.slot[4] = 0;
    t.tap("dbl");
    t.tap("song");
    assert_eq!(t.a.s.p.song_bars(), 4);
    t.tap("song");
    assert_eq!(t.a.s.p.song_bars(), 8);
    if t.a.ctl("s9").is_none() {
        t.tap("more");
    }
    t.tap("s9");
    t.until("row 10 plays", |t| t.a.s.live.playing && t.a.s.live.slot[4] == 9);
    t.tap("x4");
    t.until("track stops", |t| t.a.s.live.slot[4] < 0);
    t.tap("stopall");
    t.tap("t4");
    t.write("Lead");
    assert_eq!(t.a.s.p.tracks[4].name, "Lead");
    t.tap("t2");
    assert_eq!(t.a.s.track, 2);
    for k in ["len", "quant", "col"] {
        t.focus(k);
        t.stick(1.0);
    }
}

// ---- sound ----
#[test]
fn every_tab_of_the_sound_page_with_every_picture() {
    let mut t = T::new("sound");
    t.open(4, 0, "SOUND");
    for tab in 0..3 {
        t.tap(&format!("tab{tab}"));
        let all: Vec<(usize, f32)> = [(p::A, params::OSCS.len()), (p::F_TYPE, params::FILTERS.len()), (p::L1, params::LFOS.len()), (p::L1 + 4, params::DESTS.len())]
            .into_iter()
            .flat_map(|(i, n)| (0..n).map(move |v| (i, v as f32)))
            .collect();
        for (i, v) in all {
            t.a.s.set(4, i, v);
            t.a.relayout();
            t.frame();
            assert_eq!(t.a.s.get(4, i), v);
        }
        let ids: Vec<String> = t.a.ctls.iter().filter(|c| c.turns()).map(|c| c.at().key.clone()).collect();
        assert!(ids.len() > 8);
        for k in ids {
            t.focus(&k);
            t.tx.send(Raw::Axis(2, 1.0)).unwrap();
            t.frames(2);
            t.tx.send(Raw::Axis(2, 0.0)).unwrap();
            t.frame();
        }
    }
    t.tap("type");
    t.pick("Drums");
    assert!(t.a.s.t().drum());
    t.tap("dp5");
    assert_eq!(t.a.s.pad, 5);
    t.a.s.set(4, p::drum(5, 1), 0.9);
    t.tap("hear");
    t.tap("rst");
    assert_eq!(t.a.s.get(4, p::drum(5, 1)), params::defaults(0)[p::drum(5, 1)]);
    t.tap("steps");
    assert_eq!(soundpad::pages::NAMES[t.a.at], "NOTES");
    t.a.goto("SOUND");
    t.tap("type");
    t.pick("Synth");
    assert!(!t.a.s.t().drum());
}

// ---- effects, mixer, tape ----
#[test]
fn effects_are_chosen_moved_and_switched_off() {
    let mut t = notes("fx");
    t.a.goto("FX");
    for k in 0..4 {
        t.a.s.set(4, p::fx(k, 0), 0.0);
    }
    t.a.relayout();
    t.tap("fx0");
    t.pick("Delay");
    t.a.relayout();
    let kind = |t: &T, k: usize| params::FX[t.a.s.get(4, p::fx(k, 0)) as usize];
    assert_eq!(kind(&t, 0), "Delay");
    let on = t.a.s.on(4, p::fx(0, 1));
    t.tap("on0");
    assert_ne!(t.a.s.on(4, p::fx(0, 1)), on);
    let (id, k) = (p::fx(0, 2 + 2), format!("p4.{}", p::fx(0, 2 + 2)));
    let v = t.a.s.get(4, id);
    t.focus(&k);
    t.stick(if v > 0.5 { -1.0 } else { 1.0 });
    let v2 = t.a.s.get(4, id);
    assert_ne!(v, v2);
    // the settings and the recorded movement go along
    t.a.s.clip_mut().unwrap().lane(id)[0] = 0.25;
    t.tap("dn0");
    t.a.relayout();
    assert_eq!((kind(&t, 0), kind(&t, 1), t.a.s.get(4, id + 10)), ("Empty", "Delay", v2));
    assert_eq!(t.a.s.clip().unwrap().lanes[&(id + 10)][0], 0.25);
    t.tap("up1");
    t.a.relayout();
    assert_eq!((kind(&t, 0), kind(&t, 1)), ("Delay", "Empty"));
    t.tap("up0"); // nowhere to go
    assert_eq!(kind(&t, 0), "Delay");
    t.focus("fx0");
    t.press(&[btn::X]);
    assert_eq!(kind(&t, 0), "Empty");
}

#[test]
fn every_control_of_the_mixer() {
    let mut t = T::new("mixer");
    t.a.goto("MIXER");
    for b in 0..BUSES {
        let mut all = vec![p::VOL];
        all.extend(if b == MASTER { vec![p::LIM_GAIN] } else { vec![p::PAN] });
        if b < TRACKS {
            all.extend([p::SEND_A, p::SEND_B]);
        }
        for id in all {
            let v = t.a.s.get(b, id);
            t.focus(&format!("p{b}.{id}"));
            t.stick(if v > 0.5 { -1.0 } else { 1.0 });
            assert_ne!(t.a.s.get(b, id), v, "value {id} of {b}");
        }
        for (k, id) in [("m", p::MUTE), ("s", p::SOLO)] {
            if b < TRACKS || (b != MASTER && k == "m") {
                let v = t.a.s.on(b, id);
                t.tap(&format!("{k}{b}"));
                assert_ne!(t.a.s.on(b, id), v);
                t.tap(&format!("{k}{b}"));
                assert_eq!(t.a.s.on(b, id), v);
            }
        }
    }
    t.a.pick_bus(0);
    t.tap("n3");
    assert_eq!(t.a.s.bus, 3);
    t.tap("n3");
    assert_eq!(soundpad::pages::NAMES[t.a.at], "FX");
}

#[test]
fn mute_and_solo_are_heard() {
    let mut t = T::new("solo");
    t.a.goto("MIXER");
    t.press(&[btn::START]);
    t.until("drums", |t| t.a.s.live.peak[0][0] > 0.05);
    t.tap("m0");
    t.until("muted", |t| t.a.s.live.peak[0][0] < 0.001);
    t.tap("m0");
    t.until("back", |t| t.a.s.live.peak[0][0] > 0.05);
    t.tap("s1");
    t.until("another one alone", |t| t.a.s.live.peak[0][0] < 0.001);
}

#[test]
fn the_tape_machine() {
    let mut t = T::new("tape");
    t.a.goto("TAPE");
    let on = t.a.s.on(MASTER, p::T_ON);
    t.tap("on");
    assert_ne!(t.a.s.on(MASTER, p::T_ON), on);
    let mut seen = vec![];
    for i in 0..5 {
        t.tap(&format!("m{i}"));
        assert!(t.a.s.on(MASTER, p::T_ON), "a machine turns the tape on");
        let v: Vec<f32> = (p::T_DRIVE..=p::T_MIX).map(|i| t.a.s.get(MASTER, i)).collect();
        assert!(!seen.contains(&v), "machine {i} is like another one");
        seen.push(v);
    }
    for id in [p::T_DRIVE, p::T_BIAS, p::T_WOW, p::T_FLUTTER, p::T_HISS, p::T_AGE, p::T_MIX, p::LIM_GAIN, p::T_STOP] {
        let v = t.a.s.get(MASTER, id);
        t.focus(&format!("p{MASTER}.{id}"));
        t.stick(if v > 0.5 { -1.0 } else { 1.0 });
        assert_ne!(t.a.s.get(MASTER, id), v, "value {id}");
    }
    t.press(&[btn::START]);
    t.until("sound", |t| t.a.s.live.peak[MASTER][0] > 0.05);
    t.a.s.set(MASTER, p::T_HISS, 0.0);
    t.tap("stop");
    t.until("the reels stand", |t| t.a.s.live.peak[MASTER][0] < 0.01);
    t.tap("stop");
    t.until("they run again", |t| t.a.s.live.peak[MASTER][0] > 0.05);
}

// ---- pads and samples ----
fn sound_file(t: &T, n: &str) -> std::path::PathBuf {
    let f = t.a.s.paths.home.join(n);
    let l: Vec<f32> = (0..9600).map(|i| (i as f32 * 0.06).sin() * 0.5).collect();
    files::write_wav(&f, &Pcm { r: l.clone(), l, rate: 44100 }).unwrap();
    f
}
#[test]
fn samples_from_the_menu_and_by_dropping() {
    let mut t = T::new("samples");
    t.a.s.fresh(false);
    t.open(0, 0, "PADS");
    *t.a.answer.borrow_mut() = Some(sound_file(&t, "Hit.wav"));
    t.a.s.pad = 2;
    t.tap("smp");
    t.pick("Import");
    t.until("the sample", |t| t.a.s.t().samples[2].is_some());
    t.a.s.pad = 3;
    t.tap("smp");
    t.pick("Hit");
    assert_eq!(t.a.s.t().samples[3], t.a.s.t().samples[2]);
    assert_eq!(t.a.s.get(0, p::drum(3, 0)), params::SAMPLE as f32);
    t.tap("smp");
    t.pick("Back to a drum sound");
    assert!(t.a.s.t().samples[3].is_none());
    let f = sound_file(&t, "Drop.wav");
    t.a.s.pad = 7;
    t.a.drop_file(f.clone());
    t.until("the dropped sample", |t| t.a.s.t().samples[7].is_some());
    t.a.pick_bus(4);
    t.a.drop_file(f);
    assert!(t.a.s.message.starts_with("Choose a drum track"));
    t.a.pick_bus(0);
    let bad = t.a.s.paths.home.join("noise.wav");
    std::fs::write(&bad, "this is no sound").unwrap();
    t.a.s.hush();
    t.a.drop_file(bad);
    t.until("a message", |t| t.a.s.showing());
    assert!(t.a.s.t().samples[0].is_none());
}

#[test]
fn a_dropped_project_asks_first() {
    let mut t = notes("dropped");
    let f = t.a.s.paths.home.join("Other.soundpad");
    t.a.s.save_bundle(&f);
    t.a.s.set_bpm(77.0);
    t.a.drop_file(f.clone());
    t.pick("Cancel");
    assert_eq!(t.a.s.p.bpm, 77.0);
    t.a.drop_file(f);
    t.pick("Go on without saving");
    t.until("opened", |t| t.a.s.p.bpm != 77.0);
}

#[test]
fn playing_surface_of_the_pads_page() {
    let mut t = T::new("pads");
    t.open(4, 0, "PADS");
    t.tap("scale");
    t.pick("Dorian");
    assert_eq!(t.a.s.p.sc().name, "Dorian");
    let on = t.a.s.p.lock;
    t.tap("lock");
    assert_ne!(t.a.s.p.lock, on);
    t.tap("chords");
    assert!(t.a.s.pad_notes(0).len() >= 3, "a pad plays a chord");
    for k in ["root", "oct", "vel"] {
        t.focus(k);
        t.stick(1.0);
    }
    t.tap("pre");
    let n = t.a.menu.as_ref().unwrap().items.len();
    t.a.menu.as_mut().unwrap().sel = n - 1;
    t.press(&[btn::A]);
    assert!(!t.a.s.t().preset.is_empty());
    let (x, y) = t.mid("xy");
    t.drag((x, y), (x + 40.0, y - 60.0));
    t.tx.send(Raw::Axis(0, 0.0)).unwrap();
    t.press(&[btn::SELECT]);
    let o = t.a.s.t().octave;
    t.press(&[t.a.input.play_btn(12)]);
    assert_eq!(t.a.s.t().octave, o - 1);
    t.press(&[t.a.input.play_btn(13)]);
    assert_eq!(t.a.s.t().octave, o);
    t.open(0, 0, "PADS");
    t.press(&[btn::SELECT]);
    t.tap("kit");
    t.press(&[btn::DOWN, btn::A]);
    assert!(!t.a.s.t().preset.is_empty());
}

// ---- setup ----
#[test]
fn projects_are_saved_replaced_opened_and_deleted() {
    let mut t = T::new("projects");
    t.a.goto("SETUP");
    for k in ["open", "del"] {
        t.a.s.changed = false;
        t.tap(k);
        assert_eq!(t.a.s.message, "Nothing saved yet");
    }
    t.a.s.set_bpm(90.0);
    t.tap("save");
    t.write("One");
    assert!(t.a.s.exists("One"));
    t.a.s.set_bpm(91.0);
    t.tap("save"); // has a name now, so nothing is asked
    assert!(t.a.typing.is_none() && !t.a.s.changed);
    t.a.s.set_bpm(150.0);
    t.tap("saveas");
    t.write("Two");
    t.tap("saveas");
    t.write("One");
    t.pick("Cancel");
    assert_eq!(t.a.s.p.name, "Two");
    t.tap("open");
    t.pick("One");
    assert_eq!(t.a.s.p.bpm, 91.0, "not replaced");
    t.tap("open");
    t.pick("Two");
    t.tap("saveas");
    t.write("One");
    t.pick("Replace");
    assert_eq!((t.a.s.p.name.as_str(), t.a.s.p.bpm), ("One", 150.0));
    t.a.s.set_bpm(151.0);
    t.tap("new");
    t.pick("Save first");
    assert_eq!(t.a.s.p.name, "Untitled");
    t.tap("open");
    t.pick("One");
    assert_eq!(t.a.s.p.bpm, 151.0);
    for (sure, left) in [("Cancel", true), ("Delete", false)] {
        t.tap("del");
        t.pick("Two");
        t.pick(sure);
        assert_eq!(t.a.s.exists("Two"), left);
    }
    t.tap("demo");
    assert_eq!(t.a.s.p.name, "First Light");
    std::fs::write(t.a.s.paths.home.join("x"), "").unwrap();
    t.a.s.load("Nothing of this name");
    assert!(t.a.s.message.contains("could not be opened"));
    t.a.s.delete("Nothing of this name");
    assert!(t.a.s.message.starts_with("Could not delete"));
}

#[test]
fn files_go_out_and_come_back() {
    let mut t = T::new("file");
    t.a.goto("SETUP");
    t.a.s.set_bpm(83.0);
    let f = t.a.s.paths.home.join("Mine.soundpad");
    *t.a.answer.borrow_mut() = Some(f.clone());
    t.tap("fsave");
    assert!(f.exists());
    t.a.s.set_bpm(120.0);
    *t.a.answer.borrow_mut() = Some(f);
    t.tap("fopen");
    t.pick("Go on without saving");
    t.until("opened", |t| t.a.s.p.bpm == 83.0);
    let bad = t.a.s.paths.home.join("Bad.soundpad");
    std::fs::write(&bad, "nothing").unwrap();
    t.a.s.hush();
    t.a.s.open_bundle(&bad);
    t.until("a message", |t| t.a.s.showing());
    assert_eq!(t.a.s.p.bpm, 83.0, "the open project stays");
}

#[test]
fn options_and_buttons() {
    let mut t = T::new("options");
    t.a.goto("SETUP");
    t.tap("tab2");
    let on = t.a.s.count_in();
    t.tap("count");
    assert_ne!(t.a.s.count_in(), on);
    t.focus("rq");
    t.stick(-1.0);
    t.stick(-1.0);
    assert_eq!(t.a.s.rec_snap(), 0);
    t.focus("vel");
    t.stick(-1.0);
    assert!(t.a.s.velocity() < 100);
    t.tap("full");
    assert_eq!(t.a.full.take(), Some(true));
    t.tap("tab1");
    t.tap("play3");
    t.press(&[btn::Y]);
    assert_eq!(t.a.input.play_btn(3), btn::Y);
    t.tap("usual");
    t.pick("Put back");
    assert_ne!(t.a.input.play_btn(3), btn::Y);
    t.tap("nav2");
    let (x, y) = t.mid("tab0"); // leaving gives up waiting for a button
    t.click(x, y);
    t.tap("quit");
    assert!(t.a.quit);
}

#[test]
fn panic_silences_everything() {
    let mut t = T::new("panic");
    t.a.pick_bus(4);
    t.a.s.set(4, p::AMP_R, 1.0);
    t.a.s.blip(&[57, 64], 1.0, 100);
    t.until("sound", |t| t.a.s.live.peak[MASTER][0] > 0.02);
    t.a.goto("SETUP");
    t.tap("tab2");
    t.tap("panic");
    assert_eq!(t.a.s.message, "All sound off");
    t.until("no voices", |t| t.a.s.live.voices == 0);
}

// ---- export ----
#[test]
fn exporting_clips_without_a_timeline_and_cancelling() {
    let mut t = notes("export");
    assert_eq!(t.a.s.p.song_bars(), 0);
    t.a.goto("SETUP");
    t.tap("stems");
    t.a.s.export(false); // one at a time
    t.until("done", |t| t.a.s.busy.is_none());
    let all = |t: &T| std::fs::read_dir(&t.a.s.paths.music).map_or(0, |d| d.count());
    assert_eq!(all(&t), 2, "the mix and one track");
    for f in std::fs::read_dir(&t.a.s.paths.music).unwrap() {
        let w = files::read_wav(&std::fs::read(f.unwrap().path()).unwrap()).unwrap();
        assert!(w.l.iter().any(|x| x.abs() > 0.01), "a silent file");
    }
    // the button, with an export that never ends by itself
    let job = Arc::new(files::Progress::default());
    t.a.s.busy = Some(job.clone());
    t.a.relayout();
    t.tap("stopx");
    assert!(job.cancelled.load(Relaxed));
    t.a.s.busy = None;
    t.a.relayout();
    // a cancelled export leaves nothing behind
    let x = files::Export { p: t.a.s.p.clone(), samples: t.a.s.samples.clone(), dir: t.a.s.paths.music.clone(), slots: [0; TRACKS], progress: job };
    assert!(x.run(true).unwrap().is_empty());
    assert_eq!(all(&t), 2);
    std::fs::remove_dir_all(&t.a.s.paths.music).unwrap();
    std::fs::write(&t.a.s.paths.music, "in the way").unwrap();
    t.tap("wav");
    t.until("failed", |t| t.a.s.busy.is_none());
    assert!(t.a.s.message.starts_with("Export failed"), "{}", t.a.s.message);
}

// ---- keyboard, window ----
#[test]
fn shortcuts_of_the_keyboard() {
    let mut t = notes("short");
    let cmd = Modifiers { command: true, ..Modifiers::NONE };
    t.a.s.mark("");
    t.a.s.set_bpm(66.0);
    t.mods = cmd;
    t.key(Key::Z);
    assert_ne!(t.a.s.p.bpm, 66.0);
    t.key(Key::Y);
    assert_eq!(t.a.s.p.bpm, 66.0);
    t.key(Key::Z);
    t.mods = Modifiers { shift: true, ..cmd };
    t.key(Key::Z);
    assert_eq!(t.a.s.p.bpm, 66.0);
    t.mods = cmd;
    t.key(Key::S);
    t.mods = Modifiers::NONE;
    assert!(t.a.typing.is_some());
    t.key(Key::Backspace);
    t.ev.push(Event::Text("Song".into()));
    t.frame();
    t.key(Key::Backspace);
    assert_eq!(t.a.typing.as_ref().unwrap().text, "Son");
    for k in [Key::ArrowUp, Key::ArrowLeft, Key::ArrowDown, Key::ArrowRight] {
        t.key(k);
    }
    t.key(Key::Escape);
    assert!(t.a.typing.is_none());
    t.key(Key::F11);
    assert_eq!(t.a.full, Some(true));
}

#[test]
fn the_bar_on_top() {
    let mut t = T::new("bar");
    let press = |t: &mut T, x: f32| t.click(x, 34.0);
    press(&mut t, 486.0);
    assert!(t.a.s.metro());
    press(&mut t, 50.0);
    t.until("plays", |t| t.a.s.live.playing);
    t.until("the click is heard", |t| t.a.s.live.peak[MASTER][0] > 0.01);
    press(&mut t, 486.0);
    assert!(!t.a.s.metro());
    press(&mut t, 578.0);
    assert!(t.a.s.p.song_mode);
    press(&mut t, 50.0);
    t.until("stops", |t| !t.a.s.live.playing);
    press(&mut t, 1100.0);
    assert!(t.a.play_mode);
    press(&mut t, 1100.0);
    let bpm = t.a.s.p.bpm;
    t.drag((240.0, 34.0), (240.0, 10.0));
    assert_ne!(t.a.s.p.bpm, bpm);
    press(&mut t, 890.0);
    assert_eq!(t.a.s.p.bpm, bpm, "undone");
    press(&mut t, 980.0);
    assert_ne!(t.a.s.p.bpm, bpm, "done again");
    press(&mut t, 130.0);
    t.until("records", |t| t.a.s.rec);
    press(&mut t, 130.0);
}

#[test]
fn a_right_click_removes() {
    let mut t = notes("right");
    t.click(700.0, 500.0);
    let n = t.notes().len();
    t.mouse(PointerButton::Secondary, true, 700.0, 500.0);
    t.mouse(PointerButton::Secondary, false, 700.0, 500.0);
    assert_eq!(t.notes().len(), n - 1);
}

#[test]
fn a_damaged_autosave_is_put_aside() {
    let d = home("damaged");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("autosave.json"), "{ broken").unwrap();
    let t = T::at(d.clone());
    assert!(d.join("autosave-damaged.json").exists());
    assert!(t.a.s.p.tracks[..TRACKS].iter().any(|t| t.clips[0].is_some()), "starts with the demo");
}
