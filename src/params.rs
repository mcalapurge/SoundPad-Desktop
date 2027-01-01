//! What every value is called, its range and how it reads.
use crate::engine::*;

#[derive(Clone, Copy)]
pub enum Fmt {
    Pct,
    Signed,
    Cut,
    Attack,
    Decay,
    Pan,
    Fader,
    Send,
    Whole,
    Cents,
    /// a * k^v in Hz.
    Hz(f32, f32),
    /// v * this many dB.
    Gain(f32),
    By(fn(f32) -> String),
}
type Names = &'static [&'static str];

/// One adjustable value. `names` makes it a list of choices; `whole` a whole number.
#[derive(Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub def: f32,
    pub min: f32,
    pub max: f32,
    pub names: Option<Names>,
    pub whole: bool,
    pub fmt: Fmt,
}
pub fn round(x: f32) -> i32 {
    (x + 0.5).floor() as i32
}
fn plus(n: i32, unit: &str) -> String {
    format!("{}{n}{unit}", if n > 0 { "+" } else { "" })
}
fn hz(f: f32) -> String {
    if f < 1000.0 {
        format!("{} Hz", round(f))
    } else if f < 10000.0 {
        format!("{:.2} k", f / 1000.0)
    } else {
        format!("{:.1} k", f / 1000.0)
    }
}
fn sec(s: f32) -> String {
    if s < 0.01 {
        format!("{:.1} ms", s * 1000.0)
    } else if s < 1.0 {
        format!("{} ms", round(s * 1000.0))
    } else {
        format!("{s:.2} s")
    }
}
fn db(d: f32) -> String {
    if d < -70.0 {
        "-inf".into()
    } else if d.abs() < 0.05 {
        "0.0 dB".into()
    } else {
        format!("{d:+.1} dB")
    }
}
fn cut(v: f32) -> String {
    hz(20.0 * 1000f32.powf(v))
}
impl Spec {
    pub fn text(&self, v: f32) -> String {
        if let Some(n) = self.names.and_then(|n| n.get(round(v) as usize)) {
            return n.to_string();
        }
        match self.fmt {
            Fmt::Pct => format!("{}%", round(v * 100.0)),
            Fmt::Signed => plus(round(v * 100.0), ""),
            Fmt::Cut => cut(v),
            Fmt::Attack => sec(attack_sec(v)),
            Fmt::Decay => sec(decay_sec(v)),
            Fmt::Pan => match round(v * 50.0) {
                0 => "C".into(),
                n if n < 0 => format!("{} L", -n),
                n => format!("{n} R"),
            },
            Fmt::Fader => db(if v < 0.01 { -99.0 } else { 20.0 * (2.0 * v * v * v).log10() }),
            Fmt::Send => db(if v < 0.01 { -99.0 } else { 40.0 * v.log10() }),
            Fmt::Whole => plus(round(v), ""),
            Fmt::Cents => plus(round(v * 50.0), " ct"),
            Fmt::Hz(a, k) => hz(a * k.powf(v)),
            Fmt::Gain(d) => db(v * d),
            Fmt::By(f) => f(v),
        }
    }
    pub fn fit(&self, v: f32) -> f32 {
        let v = v.clamp(self.min, self.max);
        if self.whole { round(v) as f32 } else { v }
    }
    pub fn span(&self) -> f32 {
        self.max - self.min
    }
    pub fn norm(&self, v: f32) -> f32 {
        (v - self.min) / self.span()
    }
    /// Whether anything is behind this number at all.
    pub fn used(&self) -> bool {
        self.name != "-"
    }
}

const fn amount(name: &'static str, def: f32, fmt: Fmt) -> Spec {
    Spec { name, def, min: 0.0, max: 1.0, names: None, whole: false, fmt }
}
const fn pct(name: &'static str, def: f32) -> Spec {
    amount(name, def, Fmt::Pct)
}
/// -1..1.
const fn both(name: &'static str, def: f32, fmt: Fmt) -> Spec {
    Spec { min: -1.0, ..amount(name, def, fmt) }
}
const fn list(name: &'static str, def: f32, names: Names) -> Spec {
    Spec { name, def, min: 0.0, max: names.len() as f32 - 1.0, names: Some(names), whole: true, fmt: Fmt::Whole }
}
const fn whole(name: &'static str, def: f32, min: f32, max: f32, fmt: Fmt) -> Spec {
    Spec { name, def, min, max, names: None, whole: true, fmt }
}

pub const DIVS: [&str; 12] = ["4 bars", "2 bars", "1 bar", "1/2", "1/4 .", "1/4", "1/8 .", "1/8", "1/8 T", "1/16", "1/16 T", "1/32"];
pub const FILTERS: [&str; 12] = ["LP 12", "LP 24", "HP 12", "HP 24", "Band", "Notch", "Ladder 24", "JP LP 12", "JP LP 24", "JP Band", "JP HP 24", "Acid 303"];
pub const TABLES: [&str; 16] =
    ["Basic Morph", "Pulse Width", "Harmonics", "Vowels", "Bell", "FM Soft", "FM Hard", "Sync", "Organ", "Glass", "Stepped", "Growl", "Choir", "Metal", "Folder", "Spectra"];
pub const OSCS: [&str; 6] = ["Saw", "Square", "Triangle", "Sine", "Super Saw", "Wavetable"];
pub const LFOS: [&str; 7] = ["Sine", "Triangle", "Ramp dn", "Ramp up", "Square", "Random", "Drift"];
pub const DESTS: [&str; 9] = ["Off", "Pitch", "Cutoff", "Shape A", "Shape B", "Level", "Pan", "Resonance", "FM"];
pub const MODELS: [&str; 18] = [
    "Kick 808", "Kick 909", "Kick Hard", "Snare 808", "Snare 909", "Clap", "Hat Closed", "Hat Open", "Rim", "Tom", "Conga", "Cowbell", "Clave", "Crash", "Ride", "Shaker", "Zap", "Sample",
];
pub const FX: [&str; 16] = ["Empty", "EQ", "Compressor", "Drive", "Crusher", "Chorus", "Flanger", "Phaser", "Delay", "Tape Echo", "Reverb", "Tape", "Filter", "Pump", "Tremolo", "Width"];
const ONOFF: Names = &["Off", "On"];
pub const SAMPLE: i32 = 17;
pub const SUPER: i32 = 4;
pub const TABLE: i32 = 5;

const NONE: Spec = pct("-", 0.0);
const FILTER: Fmt = Fmt::Cut;

fn osc(i: usize, a: bool) -> Spec {
    match i {
        0 => list("Wave", 0.0, &OSCS),
        1 => list("Table", 0.0, &TABLES),
        2 => pct("Shape", 0.0),
        3 => pct("Spread", 0.0),
        4 => whole("Octave", 0.0, -3.0, 3.0, Fmt::Whole),
        5 => whole("Semi", 0.0, -12.0, 12.0, Fmt::Whole),
        6 => both("Fine", 0.0, Fmt::Cents),
        _ => pct("Level", if a { 0.8 } else { 0.0 }),
    }
}
fn lfo(i: usize, first: bool, synced: bool) -> Spec {
    match i {
        0 => list("Wave", 0.0, &LFOS),
        1 if synced => amount("Rate", 0.5, Fmt::By(|v| DIVS[round(v * 11.0).clamp(0, 11) as usize].into())),
        1 => amount("Rate", 0.5, Fmt::By(|v| format!("{:.2} Hz", lfo_hz(v)))),
        2 => list("Sync", 0.0, ONOFF),
        3 => pct("Depth", 0.0),
        _ => list("Target", if first { 2.0 } else { 1.0 }, &DESTS),
    }
}
fn synth(id: usize, v: &[f32; NP]) -> Spec {
    match id {
        0..=7 => osc(id, true),
        8..=15 => osc(id - 8, false),
        p::SUB => pct("Sub", 0.0),
        p::NOISE => pct("Noise", 0.0),
        p::FM => pct("FM B>A", 0.0),
        p::RING => pct("Ring", 0.0),
        p::F_TYPE => list("Filter", 1.0, &FILTERS),
        p::CUT => amount("Cutoff", 0.8, FILTER),
        p::RES => pct("Reso", 0.15),
        p::F_DRIVE => pct("Drive", 0.0),
        p::F_ENV => both("Env", 0.0, Fmt::Signed),
        p::F_KEY => pct("Key", 0.3),
        p::AMP_A => amount("Attack", 0.05, Fmt::Attack),
        p::AMP_D | p::FIL_D => amount("Decay", 0.5, Fmt::Decay),
        p::AMP_S => pct("Sustain", 0.8),
        p::AMP_R | p::FIL_R => amount("Release", 0.4, Fmt::Decay),
        p::FIL_A => amount("Attack", 0.0, Fmt::Attack),
        p::FIL_S => pct("Sustain", 0.2),
        34..=38 => lfo(id - p::L1, true, v[p::L1 + 2] > 0.5),
        39..=43 => lfo(id - p::L2, false, v[p::L2 + 2] > 0.5),
        p::MODE => list("Voices", 0.0, &["Poly", "Mono", "Legato"]),
        p::GLIDE => pct("Glide", 0.0),
        p::WIDTH => pct("Stereo", 0.6),
        p::VEL_AMP => pct("Vel>Amp", 0.5),
        p::VEL_FIL => pct("Vel>Filt", 0.2),
        p::ENV_POS => both("Env>Shape", 0.0, Fmt::Signed),
        p::ENV_PITCH => both("Env>Pitch", 0.0, Fmt::Signed),
        p::DRIFT => pct("Drift", 0.15),
        p::GAIN => pct("Gain", 0.5),
        p::ARP_ON => list("Arp", 0.0, ONOFF),
        p::ARP_MODE => list("Order", 0.0, &["Up", "Down", "Up-Down", "Random", "As played", "Chord"]),
        p::ARP_RATE => list("Rate", 9.0, &DIVS),
        p::ARP_OCT => whole("Octaves", 1.0, 1.0, 4.0, Fmt::By(|v| round(v).to_string())),
        p::ARP_GATE => pct("Gate", 0.5),
        p::HP_CUT => amount("HP Cut", 0.0, Fmt::By(|v| if v < 0.003 { "Off".into() } else { cut(v * 0.85) })),
        p::HP_RES => pct("HP Reso", 0.0),
        p::T_TYPE => list("Type", 0.0, &["Synth", "Drums"]),
        _ => NONE,
    }
}
fn mix(id: usize) -> Spec {
    match id {
        p::VOL => amount("Volume", 0.794, Fmt::Fader),
        p::PAN => both("Pan", 0.0, Fmt::Pan),
        p::SEND_A => amount("Send A", 0.0, Fmt::Send),
        p::SEND_B => amount("Send B", 0.0, Fmt::Send),
        p::MUTE => list("Mute", 0.0, ONOFF),
        p::SOLO => list("Solo", 0.0, ONOFF),
        _ => NONE,
    }
}
const TAPE: [Spec; 8] =
    [pct("Drive", 0.35), pct("Bias", 0.5), pct("Wow", 0.15), pct("Flutter", 0.12), pct("Hiss", 0.1), pct("Age", 0.2), list("Speed", 1.0, &["7.5 ips", "15 ips", "30 ips"]), pct("Mix", 1.0)];
fn master(id: usize) -> Spec {
    match id {
        0..=7 => TAPE[id],
        p::T_ON => list("Tape", 0.0, ONOFF),
        p::T_STOP => amount("Stop time", 0.4, Fmt::By(|v| sec(0.15 + v * v * 2.2))),
        p::LIM_ON => list("Limiter", 1.0, ONOFF),
        p::LIM_GAIN => amount("Lim Gain", 0.0, Fmt::Gain(18.0)),
        _ => NONE,
    }
}
fn drum(i: usize, sample: bool) -> Spec {
    match (i, sample) {
        (0, _) => list("Sound", 0.0, &MODELS),
        (1, false) => both("Tune", 0.0, Fmt::By(|v| if v.abs() < 0.004 { "0 st".into() } else { format!("{:+.1} st", v * 12.0) })),
        (2, false) => pct("Decay", 0.4),
        (3, false) => pct("Tone", 0.5),
        (4, false) => pct("Snap", 0.5),
        (1, true) => both("Pitch", 0.0, Fmt::By(|v| if v.abs() < 0.002 { "0 st".into() } else { format!("{:+.1} st", v * 24.0) })),
        (2, true) => amount("Decay", 1.0, Fmt::By(|v| if v > 0.99 { "Full".into() } else { sec((0.01 + v * v * 3.0) * 2.0) })),
        (3, true) => pct("Start", 0.0),
        (4, true) => pct("Attack", 0.0),
        (5, _) => pct("Drive", 0.0),
        (6, _) => pct("Level", 0.8),
        (7, _) => both("Pan", 0.0, Fmt::Pan),
        (8, _) => both(
            "Filter",
            0.0,
            Fmt::By(|v| {
                if v.abs() < 0.011 {
                    "Off".into()
                } else if v < 0.0 {
                    format!("LP {}", cut(1.0 + v * 0.8))
                } else {
                    format!("HP {}", cut(v * 0.8))
                }
            }),
        ),
        _ => list("Choke", 0.0, &["Off", "1", "2", "3", "4"]),
    }
}
/// The values of each effect.
pub fn fx(kind: usize) -> &'static [Spec] {
    const fn div(name: &'static str, def: f32) -> Spec {
        list(name, def, &DIVS)
    }
    const DB: Fmt = Fmt::Gain(18.0);
    static ALL: [&[Spec]; 16] = [
        &[],
        &[
            both("Low", 0.0, DB),
            amount("Low Hz", 0.4, Fmt::Hz(30.0, 20.0)),
            both("Mid", 0.0, DB),
            amount("Mid Hz", 0.5, Fmt::Hz(150.0, 50.0)),
            pct("Mid Q", 0.25),
            both("High", 0.0, DB),
            amount("High Hz", 0.6, Fmt::Hz(1500.0, 9.0)),
            both("Out", 0.0, DB),
        ],
        &[
            amount("Thresh", 0.35, Fmt::Gain(-48.0)),
            amount("Ratio", 0.4, Fmt::By(|v| format!("{:.1}:1", 1.0 + v * v * 19.0))),
            amount("Attack", 0.25, Fmt::By(|v| sec(0.0002 + v * v * 0.1))),
            amount("Release", 0.3, Fmt::By(|v| sec(0.02 + v * v))),
            amount("Makeup", 0.15, Fmt::Gain(24.0)),
            pct("Mix", 1.0),
        ],
        &[list("Type", 0.0, &["Soft", "Tube", "Hard", "Fold", "Fuzz"]), pct("Drive", 0.35), amount("Tone", 0.7, Fmt::Hz(600.0, 30.0)), pct("Output", 0.7), pct("Mix", 1.0)],
        &[
            amount("Bits", 0.5, Fmt::By(|v| format!("{:.1}", 1.0 + (1.0 - v) * 14.0))),
            amount("Rate", 0.3, Fmt::By(|v| hz(48000.0 / (1.0 + v * v * 60.0)))),
            pct("Jitter", 0.0),
            amount("Tone", 0.8, Fmt::Hz(800.0, 25.0)),
            pct("Mix", 1.0),
        ],
        &[amount("Rate", 0.35, Fmt::By(|v| format!("{:.2} Hz", 0.1 * 100f32.powf(v)))), pct("Depth", 0.4), pct("Feedback", 0.0), pct("Delay", 0.3), pct("Mix", 0.5)],
        &[amount("Rate", 0.3, Fmt::By(|v| format!("{:.2} Hz", 0.03 * 100f32.powf(v)))), pct("Depth", 0.5), pct("Feedback", 0.5), pct("Delay", 0.2), pct("Mix", 0.7)],
        &[
            amount("Rate", 0.3, Fmt::By(|v| format!("{:.2} Hz", lfo_hz(v * 0.7)))),
            pct("Depth", 0.6),
            pct("Feedback", 0.5),
            pct("Centre", 0.45),
            list("Stages", 1.0, &["4", "6", "8", "10", "12"]),
            pct("Mix", 0.8),
        ],
        &[
            div("Time", 6.0),
            pct("Feedback", 0.45),
            amount("Tone", 0.6, Fmt::Hz(500.0, 36.0)),
            amount("Low cut", 0.4, Fmt::Hz(20.0, 60.0)),
            list("Ping-pong", 1.0, ONOFF),
            pct("Mod", 0.1),
            pct("Mix", 0.25),
        ],
        &[div("Time", 6.0), pct("Feedback", 0.5), pct("Wobble", 0.3), pct("Drive", 0.35), amount("Tone", 0.45, Fmt::Hz(900.0, 12.0)), pct("Spread", 0.3), pct("Mix", 0.25)],
        &[
            pct("Size", 0.55),
            amount("Decay", 0.5, Fmt::By(|v| sec(0.25 * 60f32.powf(v)))),
            pct("Damping", 0.4),
            amount("Pre-delay", 0.25, Fmt::By(|v| sec(v * v * 0.25))),
            amount("Low cut", 0.45, Fmt::Hz(20.0, 40.0)),
            pct("Width", 0.8),
            pct("Mix", 0.25),
        ],
        &TAPE,
        &[
            list("Type", 6.0, &FILTERS),
            amount("Cutoff", 0.6, FILTER),
            pct("Reso", 0.3),
            pct("Drive", 0.1),
            div("Rate", 2.0),
            both("LFO", 0.0, Fmt::Signed),
            both("Env", 0.0, Fmt::Signed),
            pct("Mix", 1.0),
        ],
        &[pct("Amount", 0.7), div("Rate", 5.0), pct("Length", 0.6), pct("Curve", 0.3)],
        &[div("Rate", 7.0), pct("Depth", 0.6), pct("Square", 0.0), pct("Stereo", 0.0)],
        &[amount("Width", 0.5, Fmt::By(|v| format!("{}%", round(v * 200.0)))), pct("Bass mono", 0.3), pct("Haas", 0.0)],
    ];
    ALL[kind.min(15)]
}

/// The description of parameter `id` on bus `b`; what a slot or pad holds decides the meaning of its values (`v` = current values).
pub fn spec(b: usize, id: usize, v: &[f32; NP]) -> Spec {
    if id >= p::DRUM {
        let i = (id - p::DRUM) % 10;
        return drum(i, round(v[id - i]) == SAMPLE);
    }
    if id >= p::FX {
        if id >= p::FX + SLOTS * 10 {
            return NONE;
        }
        let i = (id - p::FX) % 10;
        return match i {
            0 => list("Effect", 0.0, &FX),
            1 => list("On", 1.0, ONOFF),
            _ => fx(round(v[id - i]).clamp(0, 15) as usize).get(i - 2).copied().unwrap_or(NONE),
        };
    }
    if id >= 64 {
        mix(id)
    } else if b == MASTER {
        master(id)
    } else if b < TRACKS {
        synth(id, v)
    } else {
        NONE
    }
}
/// A readable name such as "Osc A Level", for automation lanes.
pub fn title(b: usize, id: usize, v: &[f32; NP]) -> String {
    let s = spec(b, id, v).name;
    match id {
        _ if id >= p::DRUM => format!("Pad {} {s}", (id - p::DRUM) / 10 + 1),
        _ if id >= p::FX => format!("{} {s}", FX[round(v[id - (id - p::FX) % 10]).clamp(0, 15) as usize]),
        0..=7 => format!("Osc A {s}"),
        8..=15 => format!("Osc B {s}"),
        26..=29 => format!("Amp {s}"),
        30..=33 => format!("Filter {s}"),
        34..=38 => format!("LFO 1 {s}"),
        39..=43 => format!("LFO 2 {s}"),
        _ => s.into(),
    }
}
/// Labels that change with the chosen wave.
pub fn osc_name(wave: i32, i: usize) -> Option<&'static str> {
    match (i, wave) {
        (p::SHAPE, SUPER) => Some("Detune"),
        (p::SHAPE, TABLE) => Some("Position"),
        (p::SHAPE, 1) => Some("Width"),
        (p::SPREAD, SUPER) => Some("Mix"),
        (p::SPREAD, _) => Some("Unison"),
        _ => None,
    }
}

/// The standard kit: model and tuning of each pad.
pub const KIT: [(i32, f32); 16] =
    [(0, 0.0), (3, 0.0), (6, 0.0), (7, 0.0), (1, 0.0), (4, 0.0), (5, 0.0), (8, 0.0), (9, -0.3), (9, 0.1), (9, 0.5), (10, 0.0), (11, 0.0), (15, 0.0), (14, 0.0), (13, 0.0)];
pub fn defaults(b: usize) -> [f32; NP] {
    let mut v = [0f32; NP];
    for (pad, k) in KIT.iter().enumerate() {
        v[p::drum(pad, 0)] = k.0 as f32;
    }
    for i in 0..NP {
        if i < p::DRUM || (i - p::DRUM) % 10 != 0 {
            v[i] = spec(b, i, &v).def;
        }
    }
    for s in 0..SLOTS {
        v[p::fx(s, 1)] = 1.0;
    }
    for (pad, k) in KIT.iter().enumerate() {
        v[p::drum(pad, 1)] = k.1;
        if matches!(k.0, 6 | 7) {
            v[p::drum(pad, 9)] = 1.0;
        }
    }
    if b == RET_A || b == RET_B {
        load(&mut v, 0, if b == RET_A { 10 } else { 8 });
        v[p::fx(0, 8)] = 1.0;
    }
    v
}
/// Puts an effect in a slot with its start values.
pub fn load(v: &mut [f32; NP], slot: usize, kind: usize) {
    v[p::fx(slot, 0)] = kind as f32;
    v[p::fx(slot, 1)] = 1.0;
    for i in 0..8 {
        v[p::fx(slot, 2 + i)] = fx(kind).get(i).map_or(0.0, |s| s.def);
    }
}
