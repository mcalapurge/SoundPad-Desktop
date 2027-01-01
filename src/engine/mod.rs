//! The sound engine, ported from the C++ engine of SoundPad for Android. [`Engine`] is the app's side of it and
//! [`Core`] the audio thread's. They share atomics for values and a queue for everything else, so neither ever waits.
mod drum;
mod dsp;
mod filter;
mod fx;
mod osc;
mod seq;
mod synth;

pub use drum::Sample;
pub use dsp::*;
pub use filter::Filter;
pub use osc::Wavetables;
pub use seq::{Block, Clip, Cmd, Core, Engine, Lane, Note, Song, Taken};

/// Tiny numbers become zero on this thread, which keeps fading tails cheap.
pub fn flush_denormals() {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let f: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) f);
        std::arch::asm!("msr fpcr, {}", in(reg) f | (1 << 24));
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let mut f: u32 = 0;
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut f);
        f |= 0x8040;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &f);
    }
}
