//! Four effects in a row on any track, return or the master.
use super::Out;
use crate::engine::{SCENES, SLOTS, TRACKS, p};
use crate::gfx::*;
use crate::params::{self, round};
use crate::ui::*;

fn place(k: usize) -> (f32, f32) {
    (8.0 + (k % 2) as f32 * 634.0, 196.0 + (k / 2) as f32 * 358.0)
}
pub(super) fn build(a: &mut App, o: &mut Out) {
    let b = a.s.bus;
    for k in 0..SLOTS {
        let (x, y) = place(k);
        let (id, on) = (p::fx(k, 0), p::fx(k, 1));
        let kind = move |a: &App| round(a.s.get(b, id)).clamp(0, 15) as usize;
        o.add(
            button(At::new(format!("fx{k}"), x + 54.0, y + 8.0, 300.0, 54.0), move |a| params::FX[kind(a)].into(), move |a| {
                let title = format!("Effect {} on {}", k + 1, a.s.p.bus_name(b));
                a.choose(title, &params::FX, Some(kind(a)), move |a, i| a.s.set(b, id, i as f32));
            })
            .alt(move |a| a.s.set(b, id, 0.0))
            .hint("A  choose an effect    X  remove"),
        );
        let now = kind(a);
        if now == 0 {
            continue;
        }
        o.add(button(At::new(format!("on{k}"), x + 362.0, y + 8.0, 84.0, 54.0), move |a| if a.s.on(b, on) { "On" } else { "Off" }.into(), move |a| a.s.flip(b, on)).on(ink::ORANGE, move |a| a.s.on(b, on)));
        o.add(label(At::new(format!("up{k}"), x + 454.0, y + 8.0, 78.0, 54.0), "<", move |a| swap(a, b, k, k.wrapping_sub(1))));
        o.add(label(At::new(format!("dn{k}"), x + 540.0, y + 8.0, 78.0, 54.0), ">", move |a| swap(a, b, k, k + 1)));
        for i in 0..params::fx(now).len() {
            o.add(param(b, p::fx(k, 2 + i), x + 8.0 + (i % 4) as f32 * 154.0, y + 72.0 + (i / 4) as f32 * 138.0, 152.0, 134.0).color(a.color(b)));
        }
    }
}
/// Trades the places of two effects; their automation moves along.
fn swap(a: &mut App, b: usize, i: usize, j: usize) {
    if j >= SLOTS {
        return;
    }
    a.s.mark("");
    let v = a.s.p.v_mut(b);
    for k in 0..10 {
        v.swap(p::fx(i, k), p::fx(j, k));
    }
    if b < TRACKS {
        for s in 0..SCENES {
            let Some(c) = &mut a.s.p.tracks[b].clips[s] else { continue };
            c.lanes = std::mem::take(&mut c.lanes)
                .into_iter()
                .map(|(id, l)| match id.checked_sub(p::FX).filter(|q| *q < SLOTS * 10) {
                    Some(q) if q / 10 == i => (p::fx(j, q % 10), l),
                    Some(q) if q / 10 == j => (p::fx(i, q % 10), l),
                    _ => (id, l),
                })
                .collect();
            a.s.push_clip(b, s);
        }
    }
    a.s.push_values(b);
    a.focus[a.at] = format!("{}{j}", if j > i { "dn" } else { "up" });
}
pub fn back(a: &mut App, g: &Gfx) {
    let (b, c) = (a.s.bus, a.color(a.s.bus));
    for k in 0..SLOTS {
        let (x, y) = place(k);
        let some = a.s.get(b, p::fx(k, 0)) > 0.0;
        g.panel(x, y, 630.0, 352.0, "", c);
        g.dot(x + 28.0, y + 35.0, 16.0, if some { c } else { ink::LINE });
        g.text((k + 1).to_string(), x + 28.0, y + 35.0, 20.0, ink::DARK).mid().bold();
        let m = a.s.live.fx[k];
        if m > 0.01 {
            g.box_r(x + 8.0, y + 64.0, 614.0 * m.clamp(0.0, 1.0), 4.0, ink::YELLOW, 1.0);
        }
        if !some {
            g.text("Sound passes from 1 to 4. Choose an effect.", x + 315.0, y + 200.0, 21.0, ink::FAINT).mid();
        }
    }
}
