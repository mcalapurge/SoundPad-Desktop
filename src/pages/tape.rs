//! The tape machine on the master, with a button that stops the reels.
use super::Out;
use crate::engine::{MASTER, p};
use crate::gfx::*;
use crate::ui::*;

#[derive(Default)]
pub struct State {
    turn: f32,
    speed: f32,
    last: u64,
    stopping: bool,
}
const MACHINES: [(&str, [f32; 8]); 5] = [
    ("Clean 30", [0.2, 0.6, 0.04, 0.03, 0.04, 0.05, 2.0, 1.0]),
    ("Warm 15", [0.4, 0.5, 0.14, 0.1, 0.1, 0.18, 1.0, 1.0]),
    ("Worn 7.5", [0.55, 0.4, 0.34, 0.28, 0.28, 0.45, 0.0, 1.0]),
    ("Cassette", [0.6, 0.3, 0.4, 0.42, 0.42, 0.6, 0.0, 1.0]),
    ("Ruined", [0.8, 0.15, 0.72, 0.6, 0.6, 0.9, 0.0, 1.0]),
];
fn stop(a: &mut App, on: bool) {
    a.pages.tape.stopping = on;
    a.s.tape_stop(on);
}
pub(super) fn build(_: &mut App, o: &mut Out) {
    let on = |a: &App| a.s.on(MASTER, p::T_ON);
    o.add(button(At::new("on", 20.0, 156.0, 180.0, 60.0), move |a| if on(a) { "Tape on" } else { "Tape off" }.into(), |a| a.s.flip(MASTER, p::T_ON)).on(ink::ORANGE, on));
    o.add(param(MASTER, p::T_SPEED, 20.0, 226.0, 180.0, 92.0));
    for (i, (n, v)) in MACHINES.iter().enumerate() {
        o.add(
            label(At::new(format!("m{i}"), 20.0, 332.0 + i as f32 * 54.0, 180.0, 48.0), n, move |a| {
                a.s.mark("");
                let m = a.s.p.v_mut(MASTER);
                m[..8].copy_from_slice(v);
                m[p::T_ON] = 1.0;
                a.s.push_values(MASTER);
            })
            .size(20.0),
        );
    }
    o.add(
        button(At::new("stop", 1060.0, 156.0, 200.0, 150.0), |a| if a.pages.tape.stopping { "STOPPING" } else { "TAPE STOP" }.into(), |a| stop(a, !a.pages.tape.stopping))
            .on(ink::RED, |a| a.pages.tape.stopping)
            .size(25.0)
            .hold(stop)
            .hint("A  stop the reels, again to let them run. By touch: hold"),
    );
    o.add(param(MASTER, p::T_STOP, 1060.0, 316.0, 200.0, 134.0));
    o.add(param(MASTER, p::LIM_ON, 1060.0, 456.0, 200.0, 92.0));
    for (i, id) in [p::T_DRIVE, p::T_BIAS, p::T_WOW, p::T_FLUTTER, p::T_HISS, p::T_AGE, p::T_MIX, p::LIM_GAIN].into_iter().enumerate() {
        o.add(param(MASTER, id, 16.0 + i as f32 * 156.0, 742.0, 156.0, 156.0).color(ink::ORANGE));
    }
}
pub fn back(a: &mut App, g: &Gfx) {
    let on = a.s.on(MASTER, p::T_ON);
    let (now, fast) = (a.s.now(), a.s.get(MASTER, p::T_SPEED));
    let run = a.s.live.playing && !a.pages.tape.stopping;
    let s = &mut a.pages.tape;
    let dt = ((now - s.last) as f32 / 1000.0).clamp(0.0, 0.1);
    s.last = now;
    s.speed += (if run { 1.0 + fast * 0.7 } else { 0.0 } - s.speed) * (dt * 4.0).min(1.0);
    s.turn = (s.turn + s.speed * dt * 130.0) % 360.0;
    let turn = s.turn;
    g.panel(8.0, 142.0, 1264.0, 580.0, "", ink::ORANGE);
    g.box_r(216.0, 156.0, 828.0, 404.0, rgb(0x202020), 12.0);
    g.frame(216.0, 156.0, 828.0, 404.0, ink::LINE, 2.0, 12.0);
    let (metal, tc) = (rgb(0xB9B9B9), rgb(0x6B4A36));
    // the tape runs from the outer edge of each reel over two rollers
    let (lx, rx) = (430.0 - g.dx(120.0), 830.0 + g.dx(120.0));
    for (x, full) in [(430.0, 128.0), (830.0, 104.0)] {
        let y = 322.0;
        g.dot(x, y, 148.0, rgb(0x2E2E2E));
        g.dot(x, y, full, rgb(0x4A3528));
        for j in 0..6 {
            let j = j as f32;
            g.arc(x, y, full - 8.0 - j * 9.0, turn + j * 50.0, 70.0, fade(ink::WHITE, 0.13), 1.5);
        }
        for j in 0..3 {
            g.spoke(x, y, turn + j as f32 * 120.0, 30.0, 142.0, metal, 15.0);
        }
        g.arc(x, y, 144.0, 0.0, 360.0, metal, 8.0);
        g.dot(x, y, 42.0, metal);
        g.dot(x, y, 15.0, ink::WELL);
    }
    g.path(&[(lx, 410.0), (420.0, 522.0), (840.0, 522.0), (rx, 410.0)], tc, 5.0);
    for x in [420.0, 840.0] {
        g.dot(x, 518.0, 15.0, rgb(0x9A9A9A));
    }
    for (i, n) in ["ERASE", "REC", "PLAY"].iter().enumerate() {
        let x = 510.0 + i as f32 * 90.0;
        g.box_r(x, 494.0, 72.0, 44.0, if on && run { rgb(0x7A4B2A) } else { rgb(0x3C3C3C) }, 5.0);
        g.text(n, x + 36.0, 516.0, 17.0, ink::TEXT).mid();
    }
    g.well(216.0, 574.0, 828.0, 136.0);
    let l = &a.s.live;
    let f = &l.scope;
    let from = (1..400).find(|i| f[i - 1] <= 0.0 && f[*i] > 0.0).unwrap_or(0);
    let pts: Vec<_> = (0..600).step_by(2).map(|i| (222.0 + 816.0 * i as f32 / 598.0, 642.0 - (f[from + i] * 62.0).clamp(-62.0, 62.0))).collect();
    g.path(&pts, if on { ink::ORANGE } else { ink::DIM }, 2.5);
    g.text("MASTER", 232.0, 594.0, 17.0, ink::FAINT);
    for k in 0..2 {
        let (y, m) = (600.0 + k as f32 * 44.0, l.peak[MASTER][k]);
        g.rbox(1066.0, y, 190.0, 26.0, ink::WELL);
        g.rbox(1066.0, y, 190.0 * level(m), 26.0, if m > 0.97 { ink::RED } else { ink::GREEN });
        g.text(["L", "R"][k], 1076.0, y + 13.0, 18.0, ink::WHITE);
    }
    if l.reduction > 0.2 {
        g.text(format!("Limiter {:.1} dB", -l.reduction), 1160.0, 580.0, 19.0, ink::YELLOW).mid();
    }
}
pub fn leave(a: &mut App) {
    a.s.watch_master(false);
    if a.pages.tape.stopping {
        stop(a, false);
    }
}
