//! Sends the engine's sound to the computer's default output.
use crate::engine::{Core, SR};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The audio thread is the only one that uses the core while a stream runs.
pub type SharedCore = Arc<Mutex<Box<Core>>>;

#[derive(Default)]
pub struct Stat {
    /// The output went away or another one became the default.
    pub lost: AtomicBool,
    load: AtomicU32,
    pub dropouts: AtomicU32,
}
impl Stat {
    pub fn load(&self) -> f32 {
        f32::from_bits(self.load.load(Relaxed))
    }
}

#[derive(Default)]
pub struct Output {
    stream: Option<cpal::Stream>,
    pub stat: Arc<Stat>,
    alive: Arc<()>,
    pub about: String,
}
impl Output {
    pub fn close(&mut self) {
        self.stream = None;
        self.alive = Arc::new(());
    }
    pub fn open(&mut self, core: &SharedCore) -> Result<(), String> {
        self.close();
        let dev = cpal::default_host().default_output_device().ok_or("This computer has no sound output")?;
        let name = dev.name().unwrap_or_default();
        let mut d = dev.default_output_config().map_err(|e| e.to_string())?;
        // ALSA puts 44.1 kHz first even when the sound server runs at the engine's own rate
        if cfg!(target_os = "linux")
            && d.sample_rate().0 as usize != SR
            && let Ok(all) = dev.supported_output_configs()
            && let Some(c) = all.filter(|c| c.channels() == d.channels() && c.sample_format() == d.sample_format()).find_map(|c| c.try_with_sample_rate(cpal::SampleRate(SR as u32)))
        {
            d = c;
        }
        let mut cfg: StreamConfig = d.config();
        // 256 frames are about 5 ms; an output that does not offer that decides for itself.
        // ALSA counts the whole queue here, which is filled a quarter at a time
        let want = if cfg!(target_os = "linux") { 1024 } else { 256 };
        if let SupportedBufferSize::Range { min, max } = d.buffer_size() {
            cfg.buffer_size = BufferSize::Fixed(want.clamp(*min, (*max).max(*min)));
        }
        let make = |cfg: &StreamConfig| match d.sample_format() {
            SampleFormat::I16 => self.make::<i16>(&dev, cfg, core),
            SampleFormat::I32 => self.make::<i32>(&dev, cfg, core),
            _ => self.make::<f32>(&dev, cfg, core),
        };
        let start = |cfg: &StreamConfig| make(cfg).and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string()));
        let s = start(&cfg).or_else(|_| {
            cfg.buffer_size = BufferSize::Default;
            start(&cfg)
        })?;
        self.stream = Some(s);
        self.stat.lost.store(false, Relaxed);
        self.about = format!("{name}, {:.1} kHz", cfg.sample_rate.0 as f32 / 1000.0);
        self.watch(name);
        Ok(())
    }
    /// Notices when headphones are plugged in or another output is chosen.
    fn watch(&self, name: String) {
        let (stat, alive) = (self.stat.clone(), Arc::downgrade(&self.alive));
        std::thread::spawn(move || {
            while alive.strong_count() > 0 {
                std::thread::sleep(Duration::from_millis(1500));
                let now = cpal::default_host().default_output_device().and_then(|d| d.name().ok());
                if now.is_some_and(|n| n != name) && alive.strong_count() > 0 {
                    stat.lost.store(true, Relaxed);
                    return;
                }
            }
        });
    }
    fn make<T: SizedSample + FromSample<f32>>(&self, dev: &cpal::Device, cfg: &StreamConfig, core: &SharedCore) -> Result<cpal::Stream, String> {
        let (core, stat, broken) = (core.clone(), self.stat.clone(), self.stat.clone());
        let (ch, rate) = (cfg.channels as usize, cfg.sample_rate.0);
        let mut b = vec![0f32; 1 << 15];
        let mut conv = (rate as usize != SR).then(|| Resampler::new(rate as f64));
        dev.build_output_stream(
            cfg,
            move |out: &mut [T], _: &_| {
                let t = Instant::now();
                let frames = out.len() / ch.max(1);
                if let Ok(mut core) = core.try_lock() {
                    for out in out.chunks_mut(ch * (b.len() / 2)) {
                        let b = &mut b[..out.len() / ch * 2];
                        match &mut conv {
                            Some(c) => c.render(&mut core, b),
                            None => core.render(b),
                        }
                        for (o, s) in out.chunks_exact_mut(ch).zip(b.chunks_exact(2)) {
                            if ch == 1 {
                                o[0] = T::from_sample((s[0] + s[1]) * 0.5);
                            } else {
                                o.fill(T::EQUILIBRIUM);
                                o[0] = T::from_sample(s[0]);
                                o[1] = T::from_sample(s[1]);
                            }
                        }
                    }
                } else {
                    out.fill(T::EQUILIBRIUM);
                }
                let l = t.elapsed().as_secs_f32() * rate as f32 / frames.max(1) as f32;
                let old = stat.load();
                stat.load.store((old + (l - old) * 0.05).to_bits(), Relaxed);
                if l > 1.0 {
                    stat.dropouts.fetch_add(1, Relaxed);
                }
            },
            move |_| broken.lost.store(true, Relaxed),
            None,
        )
        .map_err(|e| e.to_string())
    }
}

const TAPS: usize = 32;
const PHASES: usize = 256;
/// Converts the engine's 48 kHz to the rate of the device.
pub struct Resampler {
    step: f64,
    at: f64,
    table: Vec<f32>,
    old: [[f32; 2]; TAPS],
    w: usize,
    buf: [f32; 64],
    have: usize,
}
impl Resampler {
    pub fn new(rate: f64) -> Resampler {
        let step = SR as f64 / rate;
        let cut = (1.0 / step).min(1.0) * 0.95;
        let mut table = vec![0f32; (PHASES + 1) * TAPS];
        for (p, row) in table.chunks_exact_mut(TAPS).enumerate() {
            for (k, t) in row.iter_mut().enumerate() {
                let x = k as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64;
                let a = std::f64::consts::PI * x;
                let win = 0.42 + 0.5 * (a / (TAPS / 2) as f64).cos() + 0.08 * (2.0 * a / (TAPS / 2) as f64).cos();
                let sinc = if x == 0.0 { cut } else { (a * cut).sin() / a };
                *t = if x.abs() < (TAPS / 2) as f64 { (sinc * win) as f32 } else { 0.0 };
            }
            let sum: f32 = row.iter().sum();
            row.iter_mut().for_each(|t| *t /= sum);
        }
        Resampler { step, at: 0.0, table, old: [[0.0; 2]; TAPS], w: 0, buf: [0.0; 64], have: 0 }
    }
    pub fn render(&mut self, core: &mut Core, out: &mut [f32]) {
        self.run(|b| core.render(b), out)
    }
    fn run(&mut self, mut source: impl FnMut(&mut [f32]), out: &mut [f32]) {
        for o in out.chunks_exact_mut(2) {
            self.at += self.step;
            while self.at >= 1.0 {
                self.at -= 1.0;
                if self.have == 0 {
                    source(&mut self.buf);
                    self.have = 32;
                }
                let i = (32 - self.have) * 2;
                self.old[self.w] = [self.buf[i], self.buf[i + 1]];
                self.w = (self.w + 1) % TAPS;
                self.have -= 1;
            }
            let x = self.at * PHASES as f64;
            let p = x as usize;
            let f = (x - p as f64) as f32;
            let (a, b) = (&self.table[p * TAPS..][..TAPS], &self.table[(p + 1) * TAPS..][..TAPS]);
            let mut s = [0f32; 2];
            for k in 0..TAPS {
                let c = a[k] + (b[k] - a[k]) * f;
                let v = self.old[(self.w + k) % TAPS];
                s[0] += v[0] * c;
                s[1] += v[1] * c;
            }
            o.copy_from_slice(&s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resampling_keeps_a_tone_clean() {
        for rate in [44100.0, 96000.0, 192000.0] {
            let mut r = Resampler::new(rate);
            let mut n = 0.0f64;
            let mut out = vec![0f32; 20000];
            r.run(
                |b| {
                    for o in b.chunks_exact_mut(2) {
                        let v = (n * 2.0 * std::f64::consts::PI * 1000.0 / SR as f64).sin() as f32;
                        o.copy_from_slice(&[v, -v]);
                        n += 1.0;
                    }
                },
                &mut out,
            );
            // fit a 1 kHz sine; whatever is left is the error
            let t = &out[2000..];
            let (mut s, mut c) = (0.0, 0.0);
            let w = |i: usize| i as f64 * 2.0 * std::f64::consts::PI * 1000.0 / rate;
            let m = (rate / 1000.0 * (t.len() as f64 / 2.0 / (rate / 1000.0)).floor()) as usize;
            for i in 0..m {
                s += t[i * 2] as f64 * w(i).sin() * 2.0 / m as f64;
                c += t[i * 2] as f64 * w(i).cos() * 2.0 / m as f64;
            }
            let e: f64 = (0..m).map(|i| (t[i * 2] as f64 - s * w(i).sin() - c * w(i).cos()).powi(2)).sum::<f64>() / m as f64;
            assert!(((s * s + c * c).sqrt() - 1.0).abs() < 0.01, "level at {rate}");
            assert!(e.sqrt() < 0.003, "error {} at {rate}", e.sqrt());
            assert!(t.chunks_exact(2).all(|x| (x[0] + x[1]).abs() < 1e-6));
        }
    }
}
