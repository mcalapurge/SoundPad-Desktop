//! Listens to the engine itself: every sound source, filter and effect, the sequencer, and values nobody should send.
use soundpad::engine::{BAR, BUSES, Clip, Cmd, Core, Engine, Lane, MASTER, NP, PPQ, RET_A, RET_B, SR, Sample, TRACKS, p};
use soundpad::params;
use std::sync::Arc;

struct E {
    e: Engine,
    c: Box<Core>,
}
impl E {
    fn new() -> E {
        let (e, c) = Engine::new();
        let mut x = E { e, c };
        for b in 0..BUSES {
            x.e.set_all(b, &params::defaults(b));
        }
        for b in [MASTER, RET_A, RET_B] {
            x.set(b, p::VOL, 0.794);
        }
        x.run(0.05);
        x
    }
    fn set(&mut self, b: usize, id: usize, v: f32) {
        self.e.set(b, id, v, false);
    }
    fn send(&mut self, c: Cmd) {
        self.e.send(c);
    }
    /// The left channel; anything that is not a number, or far too loud, ends the test.
    fn run(&mut self, sec: f32) -> Vec<f32> {
        let mut b = vec![0f32; (sec * SR as f32) as usize * 2];
        for x in b.chunks_mut(480) {
            self.e.flush();
            self.c.render(x);
        }
        assert!(b.iter().all(|x| x.is_finite() && x.abs() < 4.0), "the sound went wrong");
        b.iter().step_by(2).copied().collect()
    }
    fn drum(&mut self, pad: i32, v: [f32; 10]) {
        self.set(0, p::T_TYPE, 1.0);
        for (i, v) in v.into_iter().enumerate() {
            self.set(0, p::drum(pad as usize, i), v);
        }
        self.run(0.05);
        self.send(Cmd::NoteOn(0, pad, 1.0));
    }
}
fn peak(b: &[f32]) -> f32 {
    b.iter().fold(0.0, |a, x| a.max(x.abs()))
}
fn rms(b: &[f32]) -> f32 {
    (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt()
}
fn pitch(b: &[f32]) -> f32 {
    let at: Vec<usize> = (1..b.len()).filter(|i| b[i - 1] <= 0.0 && b[*i] > 0.0).collect();
    (at.len() - 1) as f32 * SR as f32 / (at[at.len() - 1] - at[0]) as f32
}

#[test]
fn silent_until_played_and_after_panic() {
    let mut e = E::new();
    assert!(peak(&e.run(0.2)) < 1e-5);
    e.set(0, p::AMP_R, 1.0);
    for n in [40, 52, 64] {
        e.send(Cmd::NoteOn(0, n, 1.0));
    }
    assert!(peak(&e.run(0.3)) > 0.02);
    e.send(Cmd::Panic);
    e.run(0.3);
    assert!(peak(&e.run(0.2)) < 1e-3, "panic stops even long notes");
}

#[test]
fn notes_are_in_tune() {
    for n in [45, 57, 69] {
        let mut e = E::new();
        e.set(0, p::A, 0.0);
        e.set(0, p::A + p::LEVEL, 0.8);
        e.set(0, p::B + p::LEVEL, 0.0);
        e.set(0, p::SUB, 0.0);
        e.set(0, p::NOISE, 0.0);
        e.set(0, p::CUT, 0.45);
        e.set(0, p::RES, 0.0);
        e.set(0, p::DRIFT, 0.0);
        e.set(0, p::AMP_S, 1.0);
        e.run(0.1);
        e.send(Cmd::NoteOn(0, n, 1.0));
        e.run(0.3);
        let (got, want) = (pitch(&e.run(0.5)), 440.0 * 2f32.powf((n - 69) as f32 / 12.0));
        assert!((got / want - 1.0).abs() < 0.01, "note {n}: {got} Hz instead of {want}");
    }
}

#[test]
fn every_oscillator_and_wavetable_sounds() {
    let names = params::spec(0, p::A, &params::defaults(0)).max as i32;
    for osc in 0..=names {
        for shape in [0.0, 1.0] {
            let mut e = E::new();
            e.set(0, p::A, osc as f32);
            e.set(0, p::A + p::SHAPE, shape);
            e.set(0, p::A + p::WT, shape * 15.0);
            e.set(0, p::A + p::LEVEL, 0.8);
            e.set(0, p::B + p::LEVEL, 0.0); // only A is heard; B still feeds FM and ring modulation
            e.set(0, p::FM, shape);
            e.set(0, p::RING, shape);
            e.set(0, p::CUT, 1.0);
            e.run(0.05);
            e.send(Cmd::NoteOn(0, 50, 1.0));
            assert!(rms(&e.run(0.4)) > 1e-3, "oscillator {osc}, shape {shape}");
        }
    }
}

#[test]
fn every_filter_survives_wild_settings() {
    let names = params::spec(0, p::F_TYPE, &params::defaults(0)).max as i32;
    for f in 0..=names {
        for (res, drive) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)] {
            let mut e = E::new();
            e.set(0, p::F_TYPE, f as f32);
            e.set(0, p::RES, res);
            e.set(0, p::F_DRIVE, drive);
            e.set(0, p::HP_CUT, res * 0.5);
            e.set(0, p::HP_RES, res);
            e.send(Cmd::NoteOn(0, 40, 1.0));
            e.send(Cmd::NoteOn(0, 64, 1.0));
            for c in [0.0, 1.0, 0.1, 0.9, 0.5] {
                e.set(0, p::CUT, c);
                e.run(0.1);
            }
            assert!(peak(&e.run(0.2)) > 1e-4, "filter {f} at resonance {res}, drive {drive} went silent");
        }
    }
}

#[test]
fn every_drum_sounds_and_ends() {
    for m in 0..params::SAMPLE as i32 {
        for filter in [0.0, -0.6, 0.6] {
            let mut e = E::new();
            e.drum(0, [m as f32, 0.0, 0.4, 0.5, 0.5, 0.5, 0.8, 0.0, filter, 0.0]);
            assert!(peak(&e.run(0.5)) > 1e-3, "drum {m} with filter {filter} is silent");
            e.run(10.0);
            assert!(peak(&e.run(0.1)) < 1e-4, "drum {m} never ends");
        }
    }
}

fn saw(rate: f32, n: usize) -> Arc<Sample> {
    let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.7).collect();
    Arc::new(Sample { r: l.clone(), l, rate })
}
const PLAIN: [f32; 10] = [params::SAMPLE as f32, 0.0, 1.0, 0.0, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0];

#[test]
fn samples_play_at_their_own_speed() {
    for rate in [0.5, 1.0, 2.0] {
        let mut e = E::new();
        e.send(Cmd::Sample(0, 3, Some(saw(rate, 48000))));
        e.drum(3, PLAIN);
        let hz = pitch(&e.run(0.3)[2400..]);
        let want = 0.05 * SR as f32 / std::f32::consts::TAU * rate;
        assert!((hz / want - 1.0).abs() < 0.02, "{hz} instead of {want}");
        e.run(2.0);
        assert!(peak(&e.run(0.1)) < 1e-4, "plays once");
    }
}

/// The reader refuses such samples; the engine must not read outside them even so.
#[test]
fn impossible_samples_do_no_harm() {
    for rate in [-1.0, -1e9, 0.0, 1e9, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for n in [0, 1, 2, 500] {
            let mut e = E::new();
            e.send(Cmd::Sample(0, 0, Some(saw(rate, n))));
            e.drum(0, PLAIN);
            assert!(peak(&e.run(0.3)) < 1e-4, "{n} frames at rate {rate} are played");
        }
    }
    let mut e = E::new();
    e.send(Cmd::Sample(0, 0, None));
    e.drum(0, PLAIN);
    assert!(peak(&e.run(0.1)) < 1e-4);
}

#[test]
fn every_effect_on_every_kind_of_bus() {
    for x in 1..params::FX.len() {
        for bus in [0, RET_A, MASTER] {
            for v in [0.0, 0.5, 1.0] {
                let mut e = E::new();
                let mut a = params::defaults(bus);
                params::load(&mut a, 0, x);
                e.e.set_all(bus, &a);
                e.set(bus, p::fx(0, 1), 1.0);
                (2..10).for_each(|i| e.set(bus, p::fx(0, i), v));
                e.set(0, p::SEND_A, 1.0);
                for b in [bus, 0, RET_A, MASTER] {
                    e.set(b, p::VOL, 0.794);
                }
                for play in [false, true] {
                    if play {
                        e.send(Cmd::Play(0));
                    }
                    e.send(Cmd::NoteOn(0, 57, 1.0));
                    e.run(0.7);
                    e.send(Cmd::NoteOff(0, 57));
                    e.run(0.2);
                }
            }
        }
    }
}

#[test]
fn the_limiter_holds() {
    let mut e = E::new();
    e.set(MASTER, p::LIM_ON, 1.0);
    e.set(MASTER, p::LIM_GAIN, 1.0);
    for t in 0..TRACKS {
        e.set(t, p::GAIN, 1.0);
        e.set(t, p::VOL, 1.0);
        for n in 0..8 {
            e.send(Cmd::NoteOn(t, 36 + n * 5, 1.0));
        }
    }
    // the output is cut at 1 in any case, so look below that and at what the limiter says
    let b = peak(&e.run(1.5));
    assert!(b < 0.995, "only the final cut holds it: {b}");
    assert!(e.e.sh.reduction.get() > 3.0, "{} dB", e.e.sh.reduction.get());
    e.set(MASTER, p::LIM_ON, 0.0);
    e.run(0.5);
    assert_eq!(e.e.sh.reduction.get(), 0.0);
    assert!(peak(&e.run(0.5)) > b, "without it the sound is louder");
}

#[test]
fn arpeggio_plays_every_way() {
    for mode in 0..=params::spec(0, p::ARP_MODE, &params::defaults(0)).max as i32 {
        for oct in [1.0, 4.0] {
            let mut e = E::new();
            for (i, v) in [(p::ARP_ON, 1.0), (p::ARP_MODE, mode as f32), (p::ARP_OCT, oct), (p::ARP_RATE, 9.0), (p::ARP_GATE, 0.3), (p::AMP_A, 0.0), (p::AMP_R, 0.0), (p::CUT, 1.0)] {
                e.set(0, i, v);
            }
            e.run(0.05);
            for n in [60, 64, 67] {
                e.send(Cmd::NoteOn(0, n, 1.0));
            }
            let b = e.run(1.5);
            let loud: Vec<bool> = b.chunks(240).map(|c| peak(c) > 0.01).collect();
            let starts = loud.windows(2).filter(|w| !w[0] && w[1]).count();
            assert!(starts >= 4, "mode {mode}, {oct} octaves: {starts} notes");
            for n in [60, 64, 67] {
                e.send(Cmd::NoteOff(0, n));
            }
            e.run(0.5);
            assert!(peak(&e.run(0.3)) < 1e-3, "stops when the keys are let go");
        }
    }
}

#[test]
fn every_lfo_shape_moves_every_target() {
    let d = params::defaults(0);
    for l in [p::L1, p::L2] {
        for shape in 0..=params::spec(0, l, &d).max as i32 {
            for target in 0..=params::spec(0, l + 4, &d).max as i32 {
                for sync in [0.0, 1.0] {
                    let mut e = E::new();
                    for (i, v) in [shape as f32, 0.8, sync, 1.0, target as f32].into_iter().enumerate() {
                        e.set(0, l + i, v);
                    }
                    e.send(Cmd::Play(0));
                    e.send(Cmd::NoteOn(0, 50, 1.0));
                    e.run(0.25);
                }
            }
        }
    }
}

fn clicks(at: &[i32], len: i32) -> Arc<Clip> {
    Arc::new(Clip { len, notes: at.iter().map(|s| soundpad::engine::Note { start: *s, len: 12, pitch: 0, vel: 1.0 }).collect(), lanes: vec![] })
}
/// Frames at which something starts after a silence.
fn onsets(b: &[f32]) -> Vec<usize> {
    let mut last = 0;
    let mut o = vec![];
    for (i, x) in b.iter().enumerate() {
        if x.abs() > 0.02 {
            if o.is_empty() || i - last > 4000 {
                o.push(i);
            }
            last = i;
        }
    }
    o
}
#[test]
fn the_beat_stays_exact_across_loops_and_tempo() {
    for bpm in [60.0, 120.0, 240.0] {
        let mut e = E::new();
        e.e.sh.bpm.set(bpm);
        e.drum(0, [params::MODELS.iter().position(|m| *m == "Rimshot" || *m == "Rim").unwrap() as f32, 0.0, 0.0, 0.5, 1.0, 0.0, 0.8, 0.0, 0.0, 0.0]);
        e.run(2.0);
        e.send(Cmd::Clip(0, 0, Some(clicks(&[0, PPQ, PPQ * 2, PPQ * 3], BAR))));
        e.send(Cmd::Launch(0, Some(0)));
        e.send(Cmd::Play(0));
        let o = onsets(&e.run(480.0 / bpm));
        assert_eq!(o.len(), 8, "{bpm} bpm");
        let beat = 60.0 / bpm * SR as f32;
        for (i, w) in o.windows(2).enumerate() {
            assert!(((w[1] - w[0]) as f32 - beat).abs() < 64.0, "{bpm} bpm, beat {i}: {} frames instead of {beat}", w[1] - w[0]);
        }
        e.send(Cmd::Stop);
        e.run(1.0);
        assert!(onsets(&e.run(1.0)).is_empty());
    }
}

#[test]
fn odd_clips_and_values_do_no_harm() {
    let mut e = E::new();
    let n = |start, len, pitch, vel| soundpad::engine::Note { start, len, pitch, vel };
    let notes = || vec![n(-50, 10, 60, 1.0), n(0, 0, 60, 1.0), n(5, 1_000_000, 127, 1.0), n(BAR * 9, 5, 0, 0.0), n(10, 10, 500, 1.0), n(10, 10, -5, 1.0)];
    let lanes = || vec![Lane { param: p::CUT, v: vec![] }, Lane { param: p::RES, v: vec![f32::NAN; 16] }, Lane { param: p::F_ENV, v: vec![1.0; 3] }];
    for (t, drum) in [(0, 0.0), (1, 1.0)] {
        e.set(t, p::T_TYPE, drum);
        e.send(Cmd::Clip(t, 0, Some(Arc::new(Clip { len: BAR, notes: notes(), lanes: lanes() }))));
        e.send(Cmd::Launch(t, Some(0)));
    }
    e.send(Cmd::Play(-BAR));
    e.run(5.0);
    e.send(Cmd::Seek(BAR * 1000));
    e.run(0.5);
    // every value at both ends at once
    for hi in [false, true] {
        for b in 0..BUSES {
            let d = params::defaults(b);
            for i in 0..NP {
                let s = params::spec(b, i, &d);
                e.set(b, i, if hi { s.max } else { s.min });
            }
        }
        for t in 0..TRACKS {
            e.send(Cmd::NoteOn(t, 5, 1.0));
            e.send(Cmd::NoteOn(t, 120, 1.0));
        }
        e.run(1.0);
    }
}
