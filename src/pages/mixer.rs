//! Channel strips for all tracks, both returns and the master.
use super::Out;
use crate::engine::{BUSES, MASTER, RET_A, RET_B, TRACKS, p};
use crate::gfx::*;
use crate::ui::*;

const CW: f32 = 1268.0 / BUSES as f32;
fn bus(i: usize) -> usize {
    [0, 1, 2, 3, 4, 5, 6, 7, RET_A, RET_B, MASTER][i]
}
pub(super) fn build(a: &mut App, o: &mut Out) {
    for i in 0..BUSES {
        let (b, x) = (bus(i), 6.0 + i as f32 * CW);
        o.add(
            button(At::new(format!("n{b}"), x + 2.0, 142.0, CW - 4.0, 52.0), move |a| a.s.p.bus_name(b).into(), move |a| if a.s.bus == b { a.goto("FX") } else { a.s.select(b) })
                .on(a.color(b), move |a| a.s.bus == b)
                .size(20.0)
                .hint("A  select, again for its effects"),
        );
        if b != MASTER {
            o.add(param(b, p::PAN, x, 458.0, CW, 124.0));
        }
        o.add(param(b, p::VOL, x + 2.0, 588.0, CW - 4.0, 262.0).fader());
        let switch = |k: &str, text: &str, x: f32, w: f32, id: usize, c| label(At::new(format!("{k}{b}"), x, 856.0, w, 50.0), text, move |a| a.s.flip(b, id)).on(c, move |a| a.s.on(b, id));
        if b < TRACKS {
            o.add(param(b, p::SEND_A, x, 202.0, CW, 124.0).color(ink::ORANGE));
            o.add(param(b, p::SEND_B, x, 330.0, CW, 124.0).color(ink::ORANGE));
            o.add(switch("m", "M", x + 4.0, CW / 2.0 - 6.0, p::MUTE, ink::YELLOW));
            o.add(switch("s", "S", x + CW / 2.0 + 2.0, CW / 2.0 - 6.0, p::SOLO, ink::BLUE));
        } else if b != MASTER {
            o.add(switch("m", "Mute", x + 4.0, CW - 8.0, p::MUTE, ink::YELLOW));
        } else {
            o.add(param(b, p::LIM_GAIN, x, 202.0, CW, 124.0));
            o.add(param(b, p::LIM_ON, x, 330.0, CW, 100.0));
            o.add(param(b, p::T_ON, x, 458.0, CW, 100.0));
        }
    }
}
pub fn back(a: &mut App, g: &Gfx) {
    for i in 0..BUSES {
        let x = 6.0 + i as f32 * CW;
        g.rbox(x + 1.0, 138.0, CW - 2.0, 774.0, if a.s.bus == bus(i) { rgb(0x333333) } else { ink::PANEL });
        if i == 8 || i == 10 {
            g.line(x - 0.5, 140.0, x - 0.5, 910.0, ink::FAINT, 2.0);
        }
    }
    let r = a.s.live.reduction;
    if r > 0.2 {
        g.text(format!("limit {:.1}", -r), 6.0 + 10.5 * CW, 880.0, 19.0, ink::YELLOW).mid();
    }
}
