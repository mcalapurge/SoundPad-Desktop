//! Prints what the app makes of the gamepad for some seconds: `cargo run --release --example pads -- 10`.
use soundpad::{files::Prefs, input::Input};
use std::time::{Duration, Instant};

fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut i = Input::new(&Prefs::open(std::env::temp_dir().join("soundpad-pads.json")));
    i.listen(Default::default());
    let (t, mut pad, mut out) = (Instant::now(), false, Vec::new());
    while t.elapsed() < Duration::from_secs(secs) {
        i.poll(true, || false, &mut out);
        if i.pad != pad {
            pad = i.pad;
            println!("gamepad {}", if pad { "found" } else { "gone" });
        }
        out.drain(..).for_each(|e| println!("{e:?}"));
        std::thread::sleep(Duration::from_millis(4));
    }
}
