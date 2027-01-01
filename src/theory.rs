//! Scales, chords, note suggestions, and the makers on the IDEAS page.
use crate::engine::{BAR, PPQ, STEP};
use crate::model::Note;
use crate::rng::Random;
use std::collections::HashMap;

pub struct Scale {
    pub name: &'static str,
    pub steps: &'static [i32],
}
/// A chord on step `degree` of the key. `kind` is an index into [`CHORDS`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chord {
    pub degree: i32,
    pub kind: usize,
    pub inversion: i32,
}
impl Chord {
    pub const fn new(degree: i32, kind: usize) -> Chord {
        Chord { degree, kind, inversion: 0 }
    }
    pub const fn triad(degree: i32) -> Chord {
        Chord::new(degree, 0)
    }
}

pub const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub static SCALES: [Scale; 13] = [
    Scale { name: "Minor", steps: &[0, 2, 3, 5, 7, 8, 10] },
    Scale { name: "Major", steps: &[0, 2, 4, 5, 7, 9, 11] },
    Scale { name: "Dorian", steps: &[0, 2, 3, 5, 7, 9, 10] },
    Scale { name: "Phrygian", steps: &[0, 1, 3, 5, 7, 8, 10] },
    Scale { name: "Lydian", steps: &[0, 2, 4, 6, 7, 9, 11] },
    Scale { name: "Mixolydian", steps: &[0, 2, 4, 5, 7, 9, 10] },
    Scale { name: "Harmonic Min", steps: &[0, 2, 3, 5, 7, 8, 11] },
    Scale { name: "Melodic Min", steps: &[0, 2, 3, 5, 7, 9, 11] },
    Scale { name: "Phrygian Dom", steps: &[0, 1, 4, 5, 7, 8, 10] },
    Scale { name: "Minor Penta", steps: &[0, 3, 5, 7, 10] },
    Scale { name: "Major Penta", steps: &[0, 2, 4, 7, 9] },
    Scale { name: "Blues", steps: &[0, 3, 5, 6, 7, 10] },
    Scale { name: "Chromatic", steps: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] },
];
pub const CHORDS: [&str; 8] = ["Triad", "7th", "9th", "Sus 2", "Sus 4", "Power", "6th", "Add 9"];
const STACK: [&[i32]; 8] = [&[0, 2, 4], &[0, 2, 4, 6], &[0, 2, 4, 6, 8], &[0, 1, 4], &[0, 3, 4], &[0, 4, 7], &[0, 2, 4, 5], &[0, 2, 4, 8]];

pub fn name(p: i32) -> String {
    format!("{}{}", NAMES[p.rem_euclid(12) as usize], p / 12 - 1)
}
pub fn in_scale(p: i32, root: i32, s: &Scale) -> bool {
    s.steps.contains(&(p - root).rem_euclid(12))
}
/// Nearest note of the scale; ties go down.
pub fn snap(p: i32, root: i32, s: &Scale) -> i32 {
    for d in 0..=6 {
        if in_scale(p - d, root, s) {
            return p - d;
        }
        if in_scale(p + d, root, s) {
            return p + d;
        }
    }
    p
}
/// Next note of the scale above or below `p`.
pub fn step(p: i32, dir: i32, root: i32, s: &Scale) -> i32 {
    let mut q = p + dir;
    while (0..128).contains(&q) && !in_scale(q, root, s) {
        q += dir;
    }
    q.clamp(0, 127)
}
/// Note number of scale step `d` (may be negative or beyond one octave) counted from the root in octave `oct`.
pub fn degree(d: i32, oct: i32, root: i32, s: &Scale) -> i32 {
    let n = s.steps.len() as i32;
    (oct + 1) * 12 + root + d.div_euclid(n) * 12 + s.steps[d.rem_euclid(n) as usize]
}
/// Chords need seven notes to be built from; shorter scales borrow them from the closest full one.
pub fn full(s: &'static Scale) -> &'static Scale {
    if s.steps.len() == 7 {
        s
    } else if s.steps.contains(&4) && !s.steps.contains(&3) {
        &SCALES[1]
    } else {
        &SCALES[0]
    }
}
pub fn minor(s: &'static Scale) -> bool {
    full(s).steps.contains(&3)
}

pub fn chord(c: Chord, root: i32, scale: &'static Scale, oct: i32) -> Vec<i32> {
    let s = full(scale);
    let mut n: Vec<i32> = STACK[c.kind].iter().map(|d| degree(c.degree + d, oct, root, s)).collect();
    for _ in 0..c.inversion.clamp(0, n.len() as i32 - 1) {
        let low = n.remove(0);
        n.push(low + 12);
    }
    n.sort();
    n
}
/// A chord whose lowest note is `p`; outside the scale it is moved onto it first.
pub fn stack_on(p: i32, kind: usize, root: i32, scale: &'static Scale) -> Vec<i32> {
    let s = full(scale);
    let q = snap(p, root, s);
    let mut d = (q / 12 - 1) * 7 - 7;
    while degree(d, 0, root, s) < q {
        d += 1;
    }
    STACK[kind].iter().map(|i| degree(d + i, 0, root, s)).filter(|n| (0..128).contains(n)).collect()
}
pub fn chord_name(c: Chord, root: i32, scale: &'static Scale) -> String {
    let s = full(scale);
    let r = degree(c.degree, 3, root, s);
    let above = |n: i32| degree(c.degree + n, 3, root, s) - r;
    let q = match (above(2), above(4)) {
        (3, 6) => "dim",
        (3, _) => "m",
        (_, 8) => "aug",
        _ => "",
    };
    let maj = above(6) == 11;
    let tail = match c.kind {
        0 => q.to_string(),
        1 => format!("{q}{}", if maj { "maj7" } else { "7" }),
        2 => format!("{q}{}", if maj { "maj9" } else { "9" }),
        3 => "sus2".into(),
        4 => "sus4".into(),
        5 => "5".into(),
        6 => format!("{q}6"),
        _ => format!("{q}add9"),
    };
    format!("{}{tail}", NAMES[r.rem_euclid(12) as usize])
}
pub fn roman(c: Chord, scale: &'static Scale) -> String {
    let s = full(scale);
    let r = ["I", "II", "III", "IV", "V", "VI", "VII"][c.degree.rem_euclid(7) as usize];
    if degree(c.degree + 2, 3, 0, s) - degree(c.degree, 3, 0, s) == 3 { r.to_lowercase() } else { r.to_string() }
}

fn average(l: &[i32]) -> f64 {
    l.iter().sum::<i32>() as f64 / l.len() as f64
}
/// Moves each chord to the inversion and octave closest to the one before, so the parts barely move.
pub fn voices(chords: &[Chord], root: i32, scale: &'static Scale, oct: i32, open: bool) -> Vec<Vec<i32>> {
    let mut last: Option<Vec<i32>> = None;
    chords
        .iter()
        .map(|c| {
            let base = chord(Chord { inversion: 0, ..*c }, root, scale, oct);
            let mut best = match &last {
                None if c.inversion > 0 => chord(*c, root, scale, oct),
                None => base,
                Some(l) => {
                    let cost = |o: &Vec<i32>| {
                        let a = average(o);
                        (a - average(l)).abs() + o.iter().map(|n| l.iter().map(|m| (m - n).abs()).min().unwrap_or(0)).sum::<i32>() as f64 + (a - ((oct + 1) * 12 + 6) as f64).abs() * 0.4
                    };
                    let mut v = base.clone();
                    let mut best = (f64::MAX, base.clone());
                    for _ in 0..base.len() {
                        for o in [v.clone(), v.iter().map(|n| n - 12).collect()] {
                            let k = cost(&o);
                            if k < best.0 {
                                best = (k, o);
                            }
                        }
                        let low = v.remove(0);
                        v.push(low + 12);
                        v.sort();
                    }
                    best.1
                }
            };
            last = Some(best.clone());
            if open && best.len() >= 3 {
                let n = best.remove(1);
                best.push(n + 12);
                best.sort();
            }
            best
        })
        .collect()
}

// ---- suggestions ----
/// Chord steps that usually follow step `d`, best first.
pub fn next_chords(d: i32, minor: bool) -> &'static [i32] {
    const MIN: [&[i32]; 7] = [&[5, 3, 6, 2, 4], &[4, 0, 6], &[5, 6, 3, 0], &[0, 6, 4, 5], &[0, 5, 3], &[6, 2, 3, 0], &[0, 2, 5, 4]];
    const MAJ: [&[i32]; 7] = [&[4, 5, 3, 1, 2], &[4, 3, 0], &[5, 3, 1], &[4, 0, 1, 5], &[0, 5, 3], &[3, 1, 4, 2], &[0, 5, 2]];
    (if minor { MIN } else { MAJ })[d.rem_euclid(7) as usize]
}
/// How well each note 0..127 would sit next, 0..1. `before` is the melody so far (last note at the end), `sounding` what other parts
/// play at that moment, and `strong` whether it falls on a beat.
pub fn suggest(before: &[i32], sounding: &[i32], root: i32, s: &Scale, strong: bool) -> [f32; 128] {
    let mut out = [0f32; 128];
    let n = before.len();
    let pcs: Vec<i32> = sounding.iter().map(|p| p % 12).collect();
    let centre = if n == 0 { 66.0 } else { average(&before[n.saturating_sub(8)..]) };
    for p in 24..=108 {
        if !in_scale(p, root, s) {
            continue;
        }
        let mut v = 0.35f32;
        let pc = p % 12;
        if !pcs.is_empty() {
            if pcs.contains(&pc) {
                v += if strong { 0.4 } else { 0.2 };
            }
            if pcs.iter().any(|q| matches!((q - pc).abs(), 1 | 11)) {
                v -= if strong { 0.3 } else { 0.12 };
            }
        } else if pc == root || pc == (root + 7) % 12 {
            v += if strong { 0.2 } else { 0.08 };
        }
        if let Some(&last) = before.last() {
            let j = (p - last).abs();
            v += match j {
                0 => -0.05,
                1 | 2 => 0.3,
                3 | 4 => 0.2,
                5 | 7 => 0.1,
                12 => 0.0,
                _ => -0.1 - j as f32 * 0.02,
            };
            if n > 1 {
                let prev = before[n - 2];
                if (last - prev).abs() > 4 && (p - last) * (last - prev) < 0 && j <= 4 {
                    v += 0.15; // after a leap, step back
                }
            }
            if before[n.saturating_sub(3)..].iter().filter(|q| **q == p).count() >= 2 {
                v -= 0.2;
            }
        }
        v -= ((p as f64 - centre).abs() * 0.018) as f32;
        out[p as usize] = v.clamp(0.0, 1.0);
    }
    let top = out.iter().fold(0f32, |a, b| a.max(*b));
    if top > 0.0 {
        out.iter_mut().for_each(|x| *x /= top);
    }
    out
}

// ---- makers ----
pub struct Style {
    minor: &'static [[i32; 4]],
    major: &'static [[i32; 4]],
    pub kind: usize,
}
pub const STYLE_NAMES: [&str; 8] = ["Pop", "House", "Trance", "Techno", "Lo-fi", "Synthwave", "Ambient", "Explore"];
pub static STYLES: [Style; 8] = [
    Style { minor: &[[0, 5, 2, 6], [5, 6, 0, 0], [0, 2, 5, 3]], major: &[[0, 4, 5, 3], [5, 3, 0, 4], [0, 5, 3, 4]], kind: 0 },
    Style { minor: &[[0, 3, 0, 4], [0, 6, 5, 6], [3, 0, 6, 0]], major: &[[0, 3, 5, 4], [3, 4, 2, 5]], kind: 1 },
    Style { minor: &[[0, 5, 6, 2], [5, 6, 0, 2], [0, 3, 5, 6], [0, 5, 2, 6]], major: &[[5, 3, 0, 4], [0, 4, 5, 3]], kind: 0 },
    Style { minor: &[[0, 0, 0, 1], [0, 0, 5, 0], [0, 0, 3, 3]], major: &[[0, 0, 3, 0]], kind: 1 },
    Style { minor: &[[3, 6, 2, 5], [0, 3, 6, 2], [5, 4, 0, 3]], major: &[[1, 4, 0, 5], [3, 2, 1, 0], [0, 5, 1, 4]], kind: 2 },
    Style { minor: &[[0, 5, 6, 0], [0, 2, 6, 5], [5, 6, 0, 4]], major: &[[3, 4, 5, 5], [0, 5, 3, 4]], kind: 0 },
    Style { minor: &[[0, 5, 0, 3], [5, 2, 0, 6]], major: &[[0, 3, 0, 5], [3, 0, 1, 4]], kind: 7 },
    Style { minor: &[], major: &[], kind: 0 },
];
/// `kind` None takes the chord colour of the style.
pub fn progression(style: usize, count: usize, kind: Option<usize>, scale: &'static Scale, seed: i32) -> Vec<Chord> {
    let mut r = Random::new(seed);
    let st = &STYLES[style];
    let minor = minor(scale);
    let set = if minor { st.minor } else { st.major };
    let mut base = if set.is_empty() { vec![0] } else { set[r.below(set.len() as i32) as usize].to_vec() };
    while base.len() < 4 {
        let n = next_chords(base[base.len() - 1], minor);
        let (a, b) = (r.below(n.len() as i32), r.below(n.len() as i32));
        base.push(n[a.min(b) as usize]);
    }
    let mut out = base.clone();
    while out.len() < count {
        let mut again = base.clone();
        let k = again.len();
        again[k - 1] = r.pick(next_chords(again[k - 2], minor));
        out.extend(again);
    }
    out.truncate(count);
    out.into_iter().map(|d| Chord::new(d, kind.unwrap_or(st.kind))).collect()
}
pub const RHYTHMS: [&str; 6] = ["Held", "Halves", "Stabs", "Off-beat", "Pulse", "Push"];
/// Start and length in steps.
const HITS: [&[(i32, i32)]; 6] = [
    &[(0, 16)],
    &[(0, 8), (8, 8)],
    &[(0, 2), (3, 2), (6, 3), (11, 2), (14, 2)],
    &[(2, 2), (6, 2), (10, 2), (14, 2)],
    &[(0, 1), (2, 1), (4, 1), (6, 1), (8, 1), (10, 1), (12, 1), (14, 1)],
    &[(0, 6), (6, 6), (12, 4)],
];
/// Each chord lasts one bar.
pub fn chord_notes(chords: &[Chord], rhythm: usize, root: i32, s: &'static Scale, oct: i32, open: bool) -> Vec<Note> {
    let mut out = vec![];
    for (b, v) in voices(chords, root, s, oct, open).iter().enumerate() {
        for (at, len) in HITS[rhythm] {
            out.extend(v.iter().map(|p| Note::new(b as i32 * BAR + at * STEP, len * STEP, (*p).clamp(0, 127), if *at == 0 { 100 } else { 88 })));
        }
    }
    out
}

/// What a melody should be like; all three are 0..1.
#[derive(Clone, Copy)]
pub struct Mood {
    pub density: f32,
    pub leaps: f32,
    pub repeat: f32,
}
/// The tune is made from a short idea that returns, bends to the chord of each bar and ends at rest.
pub fn melody(chords: &[Chord], bars: i32, m: Mood, oct: i32, root: i32, s: &'static Scale, seed: i32) -> Vec<Note> {
    let mut r = Random::new(seed);
    // rhythm ideas of one bar: start and length in steps
    fn idea(r: &mut Random, density: f32) -> Vec<(i32, i32)> {
        let mut l = vec![];
        let mut x = if r.float() < 0.25 { 2 } else { 0 };
        while x < 16 {
            let long = if r.float() > density {
                r.pick(&[4, 6, 8, 3])
            } else if r.float() < 0.6 {
                2
            } else if r.float() < 0.5 {
                3
            } else {
                1
            };
            let n = long.min(16 - x);
            if l.is_empty() || r.float() > 0.18 {
                l.push((x, if r.float() < 0.3 { (n - 1).max(1) } else { n }));
            }
            x += n;
        }
        l
    }
    let mut ideas = vec![idea(&mut r, m.density), idea(&mut r, m.density)];
    let mut grid = vec![];
    for i in 0..bars {
        if r.float() < m.repeat || i == 0 {
            grid.push((i % 4 == 3) as usize);
        } else {
            ideas.push(idea(&mut r, m.density));
            grid.push(ideas.len() - 1);
        }
    }
    let mut out = vec![];
    let mut shape: HashMap<usize, Vec<i32>> = HashMap::new();
    let mut at = r.pick(&[0, 2, 4]);
    let n = s.steps.len() as i32;
    for i in 0..bars {
        let tones: Vec<i32> = if chords.is_empty() { vec![root, (root + 7) % 12] } else { chord(chords[i as usize % chords.len()], root, s, 3).iter().map(|p| p % 12).collect() };
        let key = grid[i as usize];
        let old = shape.get(&key).cloned();
        let mut rec = vec![];
        let pc = |d: i32| degree(d, oct, root, s) % 12;
        for (k, &(st, len)) in ideas[key].iter().enumerate() {
            let strong = st % 4 == 0;
            let again = old.as_ref().filter(|_| r.float() < m.repeat).map(|o| o.get(k).copied().unwrap_or(at));
            let mut d = match again {
                Some(d) => d,
                None if r.float() < m.leaps * 0.6 => at + r.pick(&[-4, -3, 3, 4, 5]),
                None => at + r.pick(&[-2, -1, -1, 1, 1, 2, 0]),
            };
            if d > n + 3 {
                d -= 3;
            }
            if d < -3 {
                d += 3;
            }
            if strong {
                d += [0, 1, -1, 2, -2, 3].into_iter().find(|q| tones.contains(&pc(d + q))).unwrap_or(0);
            }
            if i == bars - 1 && k == ideas[key].len() - 1 {
                d += [0, -1, 1, -2, 2, 3, -3].into_iter().find(|q| pc(d + q) == root).unwrap_or(0);
            }
            at = d;
            rec.push(d);
            out.push(Note::new(i * BAR + st * STEP, len * STEP, degree(d, oct, root, s).clamp(0, 127), if strong { 104 } else { 82 + r.below(14) }));
        }
        shape.entry(key).or_insert(rec);
    }
    out
}
pub const BASSES: [&str; 7] = ["Root", "Octaves", "Off-beat", "Rolling", "Acid", "Walking", "Reggaeton"];
pub fn bass(chords: &[Chord], bars: i32, style: usize, oct: i32, root: i32, s: &'static Scale, seed: i32) -> Vec<Note> {
    let mut r = Random::new(seed);
    let mut out = vec![];
    let acid: Vec<(bool, i32, f32)> = (0..16)
        .map(|i| {
            let on = r.float() < 0.72 || i == 0;
            (on, r.pick(&[0, 0, 0, 12, 7, 3, 10, -2]), r.float())
        })
        .collect();
    let f = full(s);
    let nth = |b: i32| chords.get(b as usize % chords.len().max(1)).copied();
    for b in 0..bars {
        let c = nth(b).unwrap_or(Chord::triad(0));
        let mut low = degree(c.degree.rem_euclid(7), oct, root, f);
        if low > (oct + 1) * 12 + 9 {
            low -= 12;
        }
        let next = nth(b + 1).unwrap_or(c);
        let mut add = |st: i32, len: f32, p: i32, v: i32| out.push(Note::new(b * BAR + st * STEP, (len * STEP as f32) as i32, p.clamp(0, 127), v));
        match style {
            0 => [0, 6, 8, 14].map(|i| add(i, if i % 8 == 0 { 5.0 } else { 2.0 }, low, 100)).as_ref().len(),
            1 => (0..16).step_by(2).map(|i| if i % 4 == 2 { add(i, 1.6, low + 12, 88) } else { add(i, 1.6, low, 104) }).count(),
            2 => [2, 6, 10, 14].map(|i| add(i, 1.8, low, 104)).len(),
            3 => (0..16)
                .filter(|i| i % 4 != 0)
                .map(|i| {
                    let up = i == 15 && r.bool();
                    add(i, 0.8, low + if up { 12 } else { 0 }, if i % 4 == 2 { 108 } else { 84 })
                })
                .count(),
            4 => acid
                .iter()
                .enumerate()
                .filter(|(_, a)| a.0)
                .map(|(i, (_, iv, x))| add(i as i32, if *x > 0.7 { 1.3 } else { 0.6 }, snap(low + iv, root, s), if *x < 0.25 { 124 } else { 84 }))
                .count(),
            5 => {
                let t = degree(next.degree.rem_euclid(7), oct, root, f);
                let near = |d: i32| {
                    let n = degree(c.degree + d, oct, root, f);
                    if n - low > 12 { n - 12 } else { n }
                };
                let lead = step(t, if r.bool() { 1 } else { -1 }, root, s);
                [low, near(2), near(4), lead].iter().enumerate().map(|(i, p)| add(i as i32 * 4, 3.6, *p, if i == 0 { 104 } else { 92 })).count()
            }
            _ => [0, 3, 6, 8, 11, 14].map(|i| add(i, 2.0, low + if i == 11 { 12 } else { 0 }, if i % 8 == 0 { 106 } else { 88 })).len(),
        };
    }
    out
}
pub const GROOVES: [&str; 10] = ["House", "Techno", "Trance", "Hip-hop", "Trap", "Drum & Bass", "Electro", "Breakbeat", "Lo-fi", "Reggaeton"];
/// Steps per pad of the standard kit: kick 0, snare 1, closed hat 2, open hat 3, clap 6, rim 7, low tom 8, conga 11, shaker 13, ride 14.
const PATTERNS: [&[(i32, &str)]; 10] = [
    &[(0, "x...x...x...x..."), (6, "....x.......x..."), (2, "x.o.x.o.x.o.x.o."), (3, "..x...x...x...x."), (13, "oooooooooooooooo")],
    &[(0, "x...x...x...x..."), (7, "...x..x....x..x."), (2, "..x...x...x...x."), (6, "............x..."), (14, "o.o.o.o.o.o.o.o.")],
    &[(0, "x...x...x...x..."), (6, "....x.......x..."), (3, "..x...x...x...x."), (2, "xoxoxoxoxoxoxoxo")],
    &[(0, "x..x......x....."), (1, "....x.......x..."), (2, "x.o.x.o.x.o.x.oo")],
    &[(0, "x.....x...x....."), (1, "........x......."), (2, "x.x.x.xxx.x.xoxo"), (6, "........x.......")],
    &[(0, "x.........x....."), (1, "....x..o.o..x..o"), (2, "x.x.x.x.x.x.x.x.")],
    &[(0, "x..x..x...x..x.."), (1, "....x.......x..."), (2, "xoxoxoxoxoxoxoxo"), (12, "..x.....x..x....")],
    &[(0, "x.x.......x..x.."), (1, "....x..o.o..x..o"), (3, "..............x."), (2, "x.x.x.x.x.x.x...")],
    &[(0, "x......x..x....."), (1, "....x.......x..o"), (2, "x.oxx.o.x.oxx.o.")],
    &[(0, "x...x...x...x..."), (1, "...x..x....x..x."), (2, "x.o.x.o.x.o.x.o.")],
];
pub fn drums(style: usize, bars: i32, busy: f32, seed: i32) -> Vec<Note> {
    let mut r = Random::new(seed);
    let mut out: Vec<Note> = vec![];
    let mut extra = [2, 7, 11, 13, 1];
    r.shuffle(&mut extra);
    for b in 0..bars {
        for (pad, row) in PATTERNS[style] {
            for (i, c) in row.bytes().enumerate() {
                let need = if c == b'x' { 0.0 } else { 0.35 };
                if c != b'.' && busy >= need * r.float() * 1.4 {
                    let v = if c == b'x' { 108 - r.below(8) } else { 62 + r.below(16) };
                    out.push(Note::new(b * BAR + i as i32 * STEP, STEP / 2, *pad, v));
                }
            }
        }
        for i in 0..16 {
            if r.float() < (busy - 0.4) * 0.28 {
                let q = extra[r.below(2) as usize];
                let at = b * BAR + i * STEP;
                if !out.iter().any(|n| n.start == at && n.pitch == q) {
                    out.push(Note::new(at, STEP / 2, q, 50 + r.below(30)));
                }
            }
        }
        if bars > 1 && b == bars - 1 && busy > 0.3 {
            out.retain(|n| !(n.start >= b * BAR + 12 * STEP && matches!(n.pitch, 1 | 6)));
            for i in 12..16 {
                if r.float() < 0.5 + busy * 0.5 {
                    out.push(Note::new(b * BAR + i * STEP, STEP / 2, [1, 10, 9, 8][i as usize - 12], 80 + (i - 12) * 10));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|n| seen.insert((n.start, n.pitch)));
    out.sort_by_key(|n| n.start);
    debug_assert!(out.iter().all(|n| n.start < bars * PPQ * 4));
    out
}
