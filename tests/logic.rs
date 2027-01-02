//! Music theory, projects and files.
use soundpad::engine::{BAR, BUSES, NP, PADS, p};
use soundpad::files::{Paths, Samples, read_bundle, read_wav, write_bundle, write_wav, Pcm};
use soundpad::model::{Clip, Note, Project};
use soundpad::params;
use soundpad::presets;
use soundpad::theory::{self, Chord, Mood, SCALES};
use serde_json::Value;
use std::path::PathBuf;

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("soundpad-logic-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn chords_are_named_and_built_correctly() {
    let (minor, major) = (&SCALES[0], &SCALES[1]);
    assert_eq!(theory::chord(Chord::triad(0), 9, minor, 4), [69, 72, 76]);
    for (c, root, s, name) in [(Chord::triad(0), 9, minor, "Am"), (Chord::triad(5), 9, minor, "F"), (Chord::triad(6), 0, major, "Bdim"), (Chord::new(4, 1), 0, major, "G7"), (Chord::new(0, 1), 0, major, "Cmaj7")] {
        assert_eq!(theory::chord_name(c, root, s), name);
    }
    assert_eq!(theory::stack_on(60, 0, 0, major), [60, 64, 67]);
}

#[test]
fn makers_stay_in_the_scale_and_the_clip() {
    for seed in 1..40 {
        for s in SCALES.iter() {
            let root = seed % 12;
            let ch = theory::progression(seed as usize % theory::STYLES.len(), 4, None, s, seed);
            assert_eq!(ch.len(), 4);
            let m = theory::melody(&ch, 4, Mood { density: 0.6, leaps: 0.5, repeat: 0.7 }, 4, root, s, seed);
            assert!(!m.is_empty());
            assert!(m.iter().all(|n| theory::in_scale(n.pitch, root, s) && n.start >= 0 && n.len > 0 && n.end() <= 4 * BAR));
            for g in 0..theory::GROOVES.len() {
                assert!(theory::drums(g, 2, 0.8, seed).iter().all(|n| (0..PADS as i32).contains(&n.pitch) && n.start < 2 * BAR && (1..=127).contains(&n.vel)));
            }
        }
    }
}

/// The file was written by the Android app.
#[test]
fn projects_from_android_come_back_unchanged() {
    let t = include_str!("android-demo.json").trim();
    let p = Project::parse(t).unwrap();
    assert!(p.tracks.iter().any(|t| t.clips.iter().flatten().any(|c| !c.notes.is_empty())));
    // the order of the keys and 126 or 126.0 do not matter
    fn plain(v: Value) -> Value {
        match v {
            Value::Number(n) => n.as_f64().into(),
            Value::Array(l) => l.into_iter().map(plain).collect(),
            Value::Object(m) => m.into_iter().map(|(k, v)| (k, plain(v))).collect(),
            v => v,
        }
    }
    let read = |t: &str| plain(serde_json::from_str(t).unwrap());
    assert_eq!(read(&p.json()), read(t));
}

#[test]
fn projects_survive_saving() {
    let mut a = presets::demo();
    a.tracks[1].samples[3] = Some("Snap.wav".into());
    a.tracks[2].clips[1].as_mut().unwrap().lane(p::RES)[5] = 0.7;
    let b = Project::parse(&a.json()).unwrap();
    assert_eq!(a.json(), b.json());
    let l = &b.tracks[2].clips[1].as_ref().unwrap().lanes[&p::RES];
    assert!(l[4].is_nan() && (l[5] - 0.7).abs() < 1e-4);
    for k in 0..BUSES {
        for i in 0..NP {
            assert!((a.v(k)[i] - b.v(k)[i]).abs() < 1e-4, "bus {k} value {i}");
        }
    }
}

#[test]
fn damaged_projects_do_no_harm() {
    let t = presets::demo().json();
    let p = Project::parse(&t.replace("\"bpm\":126", "\"bpm\":99999")).unwrap();
    assert_eq!(p.bpm, 240.0);
    for bad in ["", "{", "[]", "null", &t[..t.len() / 2]] {
        if let Ok(p) = Project::parse(bad) {
            assert_eq!(Project::parse(&p.json()).unwrap().json(), p.json());
        }
    }
}

#[test]
fn every_value_has_a_sensible_spec() {
    for b in 0..BUSES {
        let mut v = params::defaults(b);
        for kind in 0..params::FX.len() {
            params::load(&mut v, 0, kind);
            for i in 0..NP {
                let s = params::spec(b, i, &v);
                assert!(s.min < s.max && s.def >= s.min && s.def <= s.max, "{b} {i} {}", s.name);
                assert!(!s.text(s.min).is_empty() && !s.text(s.max).is_empty());
            }
        }
    }
}

#[test]
fn clips_double_and_resize() {
    let mut c = Clip::new(BAR, vec![Note::new(0, 24, 60, 100), Note::new(192, 24, 62, 100)]);
    c.lane(21)[3] = 0.5;
    c.double();
    assert_eq!((c.notes.len(), c.len, c.lanes[&21][19]), (4, BAR * 2, 0.5));
    c.resize(BAR);
    assert_eq!(c.lanes[&21].len(), 16);
}

fn tone(hz: f32) -> Pcm {
    let l: Vec<f32> = (0..4000).map(|i| (i as f32 * hz / 44100.0 * 6.283).sin() * 0.8).collect();
    Pcm { r: l.clone(), l, rate: 44100 }
}
#[test]
fn wav_round_trip() {
    let f = dir("wav").join("a.wav");
    let a = tone(440.0);
    write_wav(&f, &a).unwrap();
    let b = read_wav(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(b.rate, 44100);
    assert!(a.l.iter().zip(&b.l).all(|(x, y)| (x - y).abs() < 1e-5));
}

#[test]
fn bundles_carry_samples_and_never_replace_a_different_one() {
    let d = dir("bundle");
    let (one, two) = (Samples::new(Paths::at(d.join("one")).home), Samples::new(Paths::at(d.join("two")).home));
    for (s, hz) in [(&one, 440.0), (&two, 880.0)] {
        write_wav(&d.join("Hit.wav"), &tone(hz)).unwrap();
        assert_eq!(s.import(&d.join("Hit.wav")).unwrap(), "Hit.wav");
    }
    let before = std::fs::read(d.join("two/Hit.wav")).unwrap();
    let mut p = presets::demo();
    p.tracks[0].samples[2] = Some("Hit.wav".into());
    let f = d.join("x.soundpad");
    write_bundle(&f, &p, &one).unwrap();
    let q = read_bundle(&f, &two).unwrap();
    let n = q.tracks[0].samples[2].clone().unwrap();
    assert_ne!(n, "Hit.wav", "the name was taken by another sound");
    assert_eq!(std::fs::read(d.join("two").join(&n)).unwrap(), std::fs::read(d.join("one/Hit.wav")).unwrap());
    assert_eq!(std::fs::read(d.join("two/Hit.wav")).unwrap(), before);
    // a second time the same sound is found again
    assert_eq!(read_bundle(&f, &two).unwrap().tracks[0].samples[2], Some(n));
    assert_eq!(two.names().len(), 2);
    // bare projects can be opened too, and rubbish gives a message
    std::fs::write(d.join("p.json"), p.json()).unwrap();
    assert_eq!(read_bundle(&d.join("p.json"), &two).unwrap().json(), p.json());
    std::fs::write(d.join("bad.soundpad"), b"PK not a zip").unwrap();
    assert!(read_bundle(&d.join("bad.soundpad"), &two).is_err());
}

#[test]
fn a_bundle_cannot_write_outside_the_sample_folder() {
    use std::io::Write;
    let d = dir("evil");
    let f = d.join("e.soundpad");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("project.json", o).unwrap();
    z.write_all(presets::demo().json().as_bytes()).unwrap();
    z.start_file("samples/../../evil.wav", o).unwrap();
    write_wav(&d.join("t.wav"), &tone(300.0)).unwrap();
    z.write_all(&std::fs::read(d.join("t.wav")).unwrap()).unwrap();
    z.finish().unwrap();
    assert!(read_bundle(&f, &Samples::new(d.join("a/b/samples"))).is_err());
    assert!(!d.join("a/evil.wav").exists() && !d.join("a/b/evil.wav").exists() && !d.join("evil.wav").exists());
}

#[test]
fn damaged_bundles_are_refused() {
    use std::io::Write;
    let d = dir("damaged");
    let s = Samples::new(d.join("s"));
    write_wav(&d.join("t.wav"), &tone(300.0)).unwrap();
    let good = std::fs::read(d.join("t.wav")).unwrap();
    let make = |names: usize, b: &[u8]| {
        let f = d.join("x.soundpad");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("project.json", o).unwrap();
        z.write_all(presets::demo().json().as_bytes()).unwrap();
        for i in 0..names {
            z.start_file(format!("samples/{i}.wav"), o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        f
    };
    for rate in [-48000i32, 0, 999, i32::MAX] {
        let mut b = good.clone();
        b[24..28].copy_from_slice(&rate.to_le_bytes());
        assert!(read_bundle(&make(1, &b), &s).is_err(), "{rate}");
    }
    assert!(read_bundle(&make(129, &good), &s).is_err());
    assert!(s.names().is_empty());
    assert!(read_bundle(&make(128, &good), &s).is_ok());
}

#[test]
fn a_missing_sample_is_not_left_out_silently() {
    let d = dir("missing");
    let mut p = presets::demo();
    p.tracks[0].samples[2] = Some("Gone.wav".into());
    let f = d.join("x.soundpad");
    std::fs::write(&f, "older").unwrap();
    assert!(write_bundle(&f, &p, &Samples::new(d.join("s"))).unwrap_err().contains("Gone is missing"));
    assert_eq!(std::fs::read(&f).unwrap(), b"older");
}

#[test]
fn imports_at_the_same_time_keep_their_own_files() {
    let d = dir("many");
    let s = Samples::new(d.join("s"));
    let all: Vec<_> = (0..12)
        .map(|i| {
            let (s, from) = (s.clone(), d.join(format!("{i}")));
            std::fs::create_dir_all(&from).unwrap();
            write_wav(&from.join("Hit.wav"), &tone(200.0 + i as f32)).unwrap();
            std::thread::spawn(move || s.import(&from.join("Hit.wav")).unwrap())
        })
        .collect();
    let all: Vec<String> = all.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 12);
}

#[test]
fn steamos_is_recognised() {
    for (t, id) in [("NAME=\"SteamOS\"\nID=steamos\nID_LIKE=arch\n", "steamos"), ("ID=\"steamos\"", "steamos"), ("ID='steamos'\r\n", "steamos"), ("ID_LIKE=steamos\nID=arch", "arch"), ("", "")] {
        assert_eq!(soundpad::files::os_id(t), id, "{t}");
    }
}

/// Both directions with the Android app's own code; see tools/exchange.sh.
#[test]
fn exchange_with_android() {
    let Some(x) = std::env::var_os("SOUNDPAD_EXCHANGE").map(PathBuf::from) else { return };
    let d = dir("exchange");
    let s = Samples::new(d.join("s"));
    write_wav(&d.join("Hit.wav"), &tone(440.0)).unwrap();
    s.import(&d.join("Hit.wav")).unwrap();
    let mut p = presets::demo();
    p.tracks[0].samples[2] = Some("Hit.wav".into());
    write_bundle(&x.join("from-desktop.soundpad"), &p, &s).unwrap();
    let f = x.join("from-android.soundpad");
    if f.exists() {
        let t = Samples::new(d.join("t"));
        assert_eq!(read_bundle(&f, &t).unwrap().json(), p.json());
        assert!(t.get("Hit.wav").is_some());
        println!("read the file from Android");
    }
}

#[test]
fn steps_through_every_scale() {
    for s in &theory::SCALES {
        for root in 0..12 {
            for n in 20..100 {
                let (up, down) = (theory::step(n, 1, root, s), theory::step(n, -1, root, s));
                assert!(down < n && n < up, "{} {root} {n}", s.name);
                assert!(theory::in_scale(up, root, s) && theory::in_scale(down, root, s));
            }
        }
    }
}

#[test]
fn every_kind_of_chord_has_a_name_and_notes() {
    for s in &theory::SCALES {
        for kind in 0..theory::CHORDS.len() {
            for degree in 0..7 {
                let c = theory::Chord { degree, kind, inversion: degree % 3 };
                let n = theory::chord(c, 9, s, 4);
                assert!(n.len() >= 2 && n.iter().all(|n| (0..128).contains(n)), "{} {kind} {degree}: {n:?}", s.name);
                assert!(!theory::chord_name(c, 9, s).is_empty() && !theory::roman(c, s).is_empty());
            }
        }
    }
}

#[test]
fn exports_at_the_same_moment_keep_their_own_files() {
    let d = dir("reserve");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("Song.wav"), "an older export").unwrap();
    let all: Vec<_> = (0..16).map(|_| d.clone()).map(|d| std::thread::spawn(move || soundpad::files::reserve(&d, "Song.wav").unwrap())).collect();
    let names: std::collections::HashSet<_> = all.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(names.len(), 16);
    assert!(!names.contains(&d.join("Song.wav")));
    names.iter().for_each(|f| std::fs::remove_file(f).unwrap()); // what cancelling does
    assert_eq!(std::fs::read_to_string(d.join("Song.wav")).unwrap(), "an older export");
}
