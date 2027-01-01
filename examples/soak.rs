//! Plays the demo song through the real output for some seconds and reports dropouts: `cargo run --release --example soak -- 10`.
use soundpad::{files::Paths, studio::Studio};
use std::time::{Duration, Instant};

fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let home = std::env::temp_dir().join("soundpad-soak");
    let mut s = Studio::new(Paths::at(home), true);
    s.set_song(true);
    s.play(4);
    let (t, mut load, mut peak) = (Instant::now(), 0f32, 0f32);
    while t.elapsed() < Duration::from_secs(secs) {
        s.frame();
        load = load.max(s.live.load);
        peak = peak.max(s.live.peak[soundpad::engine::MASTER][0]);
        std::thread::sleep(Duration::from_millis(16));
    }
    println!("{}\nbar {:.1}, loudest {peak:.2}, highest load {:.0}%, dropouts {}", s.out.about, s.live.pos / soundpad::engine::BAR as f32 + 1.0, load * 100.0, s.live.dropouts);
    s.close();
}
