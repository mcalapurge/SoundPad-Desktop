//! Checks that this engine sounds the same as the Android app's C++ engine: plays the same scenes on both and subtracts.
//! Run: cargo run --release --example compare -- ../SoundPad/app/src/main/cpp/engine.h
use soundpad::{engine::*, params, presets, rng::Random};
use std::{fmt::Write, process::Command, sync::Arc};

struct Scene {
    text: String,
    e: Engine,
    c: Box<Core>,
    out: Vec<f32>,
    marks: Vec<(String, usize)>,
}
fn h(v: f32) -> String {
    format!("{:x}", v.to_bits())
}
impl Scene {
    fn fresh(&mut self, name: impl Into<String>) {
        self.text += "new\n";
        (self.e, self.c) = Engine::new();
        self.marks.push((name.into(), self.out.len()));
    }
    fn set(&mut self, b: usize, i: usize, v: f32) {
        writeln!(self.text, "set {b} {i} {} 0", h(v)).unwrap();
        self.e.set(b, i, v, false);
    }
    fn all(&mut self, b: usize, v: &[f32; NP]) {
        v.iter().enumerate().for_each(|(i, v)| self.set(b, i, *v));
    }
    fn cmd(&mut self, c: Cmd) {
        let (k, t, a, v) = match &c {
            Cmd::NoteOn(t, n, v) => (0, *t, *n, *v),
            Cmd::NoteOff(t, n) => (1, *t, *n, 0.0),
            Cmd::Play(a) => (2, 0, *a, 0.0),
            Cmd::Stop => (3, 0, 0, 0.0),
            Cmd::Launch(t, s) => (4, *t, s.map_or(-1, |s| s as i32), 0.0),
            _ => unreachable!(),
        };
        writeln!(self.text, "cmd {k} {t} {a} {}", h(v)).unwrap();
        self.e.send(c);
    }
    fn flags(&mut self, bpm: f32, swing: f32, song: bool, metro: bool, stop: bool, stem: i32) {
        writeln!(self.text, "flags {} {} {} {} {} {stem}", h(bpm), h(swing), song as i32, metro as i32, stop as i32).unwrap();
        let s = &self.e.sh;
        s.bpm.set(bpm);
        s.swing.set(swing);
        use std::sync::atomic::Ordering::Relaxed;
        s.song_mode.store(song, Relaxed);
        s.metro.store(metro, Relaxed);
        s.tape_stop.store(stop, Relaxed);
        s.stem.store(stem, Relaxed);
    }
    fn clip(&mut self, t: usize, s: usize, c: &soundpad::model::Clip) {
        write!(self.text, "clip {t} {s} {} {}", c.len, c.notes.len()).unwrap();
        for n in &c.notes {
            write!(self.text, " {} {} {} {}", n.start, n.len, n.pitch, h(n.vel as f32 / 127.0)).unwrap();
        }
        write!(self.text, " {}", c.lanes.len()).unwrap();
        for (k, l) in &c.lanes {
            write!(self.text, " {k} {} {}", l.len(), l.iter().map(|x| h(*x)).collect::<Vec<_>>().join(" ")).unwrap();
        }
        self.text += "\n";
        self.e.send(Cmd::Clip(
            t,
            s,
            Some(Arc::new(Clip {
                len: c.len,
                notes: c.notes.iter().map(|n| Note { start: n.start, len: n.len, pitch: n.pitch, vel: n.vel as f32 / 127.0 }).collect(),
                lanes: c.lanes.iter().map(|(k, v)| Lane { param: *k, v: v.clone() }).collect(),
            })),
        ));
    }
    fn run(&mut self, sec: f32) {
        let n = (sec * 48000.0) as usize / BL * BL;
        writeln!(self.text, "run {n}").unwrap();
        let at = self.out.len();
        self.out.resize(at + n * 2, 0.0);
        self.c.render(&mut self.out[at..]);
    }
}

fn main() {
    let header = std::fs::canonicalize(std::env::args().nth(1).expect("path of engine.h")).unwrap();
    let (e, c) = Engine::new();
    let mut s = Scene { text: String::new(), e, c, out: vec![], marks: vec![] };
    let d = params::defaults(0);
    for x in &presets::SYNTH {
        s.fresh(x.name);
        let mut q = presets::blank();
        presets::apply_synth(&mut q.tracks[0], x);
        s.all(0, &q.tracks[0].v);
        s.all(MASTER, &q.buses[0]);
        s.run(0.05);
        for n in [45, 57, 60, 64] {
            s.cmd(Cmd::NoteOn(0, n, 0.8));
            s.run(0.25);
        }
        for n in [45, 57, 60, 64] {
            s.cmd(Cmd::NoteOff(0, n));
        }
        s.run(1.0);
    }
    for (k, name) in presets::kits().enumerate() {
        s.fresh(name);
        let mut q = presets::blank();
        presets::apply_kit(&mut q.tracks[0], k);
        q.tracks[0].v[p::drum(4, p::D_MODEL)] = params::SAMPLE as f32;
        q.tracks[0].v[p::drum(5, p::D_FILTER)] = -0.5;
        q.tracks[0].v[p::drum(6, p::D_FILTER)] = 0.5;
        s.all(0, &q.tracks[0].v);
        s.all(MASTER, &q.buses[0]);
        let w: Vec<f32> = (0..9000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        s.text += &format!("sample 0 4 {} {} {}\n", h(0.91875), w.len(), w.iter().map(|x| format!("{} {}", h(*x), h(-*x))).collect::<Vec<_>>().join(" "));
        s.e.send(Cmd::Sample(0, 4, Some(Arc::new(Sample { l: w.clone(), r: w.iter().map(|x| -x).collect(), rate: 0.91875 }))));
        for i in 0..16 {
            s.cmd(Cmd::NoteOn(0, i, 0.9));
            s.run(0.2);
        }
        s.run(1.0);
    }
    let mut r = Random::new(5);
    for kind in 1..16 {
        for v in 0..4 {
            s.fresh(format!("{} {v}", params::FX[kind]));
            let mut t = d;
            params::load(&mut t, 0, kind);
            for i in (0..8).filter(|_| v > 0) {
                let q = params::spec(0, p::fx(0, 2 + i), &t);
                t[p::fx(0, 2 + i)] = q.fit(q.min + q.span() * r.float());
            }
            s.all(0, &t);
            s.all(MASTER, &params::defaults(MASTER));
            s.flags(120.0, 0.0, false, false, false, -1);
            s.cmd(Cmd::Play(0));
            s.run(0.05);
            s.cmd(Cmd::NoteOn(0, 57, 1.0));
            s.run(0.5);
            s.cmd(Cmd::NoteOff(0, 57));
            s.run(1.0);
        }
    }
    for kind in 0..12 {
        s.fresh(format!("filter {}", params::FILTERS[kind]));
        let mut t = d;
        t[p::F_TYPE] = kind as f32;
        (t[p::CUT], t[p::RES], t[p::F_ENV], t[p::F_DRIVE], t[p::HP_CUT]) = (0.5, 0.8, 0.4, 0.4, 0.2);
        s.all(0, &t);
        s.all(MASTER, &params::defaults(MASTER));
        s.cmd(Cmd::NoteOn(0, 45, 1.0));
        s.run(1.0);
    }
    for mode in 0..6 {
        s.fresh(format!("arpeggio {mode}"));
        let mut t = d;
        (t[p::ARP_ON], t[p::ARP_MODE], t[p::ARP_OCT]) = (1.0, mode as f32, 2.0);
        s.all(0, &t);
        s.all(MASTER, &params::defaults(MASTER));
        for n in [67, 60, 64] {
            s.cmd(Cmd::NoteOn(0, n, 0.8));
        }
        s.run(1.5);
        s.cmd(Cmd::NoteOff(0, 60));
        s.run(0.5);
    }
    let q = presets::demo();
    for song in [false, true] {
        s.fresh(if song { "demo song" } else { "demo clips" });
        for b in 0..BUSES {
            s.all(b, q.v(b));
        }
        for (t, x) in q.tracks.iter().enumerate() {
            for (i, c) in x.clips.iter().enumerate().filter_map(|(i, c)| Some((i, c.as_ref()?))) {
                s.clip(t, i, c);
            }
        }
        let b: [Vec<Block>; TRACKS] = std::array::from_fn(|t| q.tracks[t].blocks.iter().map(|b| Block { start: b.bar * BAR, len: b.bars * BAR, clip: b.clip }).collect());
        write!(s.text, "song {} 0 0 0 {}", q.song_bars() * BAR, b.iter().map(Vec::len).sum::<usize>()).unwrap();
        for (t, b) in b.iter().enumerate() {
            b.iter().for_each(|b| write!(s.text, " {t} {} {} {}", b.start, b.len, b.clip).unwrap());
        }
        s.text += "\n";
        s.e.send(Cmd::Song(Arc::new(Song { b, end: q.song_bars() * BAR, ..Default::default() })));
        s.flags(q.bpm, if song { 0.0 } else { 0.4 }, song, !song, false, -1);
        if song {
            s.cmd(Cmd::Play(0));
            s.run(50.0);
        } else {
            (0..8).for_each(|t| s.cmd(Cmd::Launch(t, Some(1))));
            s.cmd(Cmd::Play(-BAR));
            s.run(6.0);
            (0..8).for_each(|t| s.cmd(Cmd::Launch(t, Some(3))));
            s.run(5.0);
            s.flags(q.bpm, 0.4, false, false, true, -1);
            s.run(1.0);
            s.flags(q.bpm, 0.4, false, false, false, 3);
            s.run(2.0);
            s.cmd(Cmd::Stop);
            s.run(2.0);
        }
    }

    let dir = std::env::temp_dir().join("soundpad-compare");
    std::fs::create_dir_all(&dir).unwrap();
    let (scene, raw, bin) = (dir.join("scene.txt"), dir.join("cpp.raw"), dir.join("scene"));
    std::fs::write(&scene, &s.text).unwrap();
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/compare/scene.cpp");
    let ok = Command::new("c++").args(["-std=c++17", "-O2", "-ffp-contract=off", &format!("-DENGINE=\"{}\"", header.display()), src, "-o"]).arg(&bin).status().unwrap().success();
    assert!(ok, "the C++ engine did not compile");
    assert!(Command::new(&bin).arg(&scene).arg(&raw).status().unwrap().success(), "the C++ engine stopped");
    let cpp: Vec<f32> = std::fs::read(&raw).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!(cpp.len(), s.out.len());
    s.marks.push((String::new(), cpp.len()));
    let (mut same, mut worst, mut bad) = (0, -200f64, 0);
    let db = |x: f64| 10.0 * (x + 1e-20).log10();
    for m in s.marks.windows(2) {
        let (a, b) = (&s.out[m[0].1..m[1].1], &cpp[m[0].1..m[1].1]);
        let n = a.len() as f64;
        let level = db(b.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / n);
        let diff = db(a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>() / n) - level;
        let exact = a.iter().zip(b).all(|(x, y)| x == y);
        same += exact as i32;
        if !exact {
            worst = worst.max(diff);
            let first = a.iter().zip(b).position(|(x, y)| (x - y).abs() > 1e-5).map_or(-1, |i| i as i64 / 2);
            println!("{:<22} level {level:6.1} dB, difference {diff:6.1} dB, first above 1e-5 at frame {first}", m[0].0);
        }
        bad += (!exact && diff > -60.0) as i32;
        assert!(level > -70.0, "{} is silent", m[0].0);
    }
    println!("{} scenes, {same} identical to the last bit, largest difference {worst:.1} dB, {bad} too different", s.marks.len() - 1);
    std::process::exit((bad > 0) as i32);
}
