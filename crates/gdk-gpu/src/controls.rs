//! mac: live in-game controls. The hotkeys (`gdk-hle`, gameinput) change
//! these; the present and the frame clock read them. Plain std, so its
//! tests run everywhere.
//!
//! Each starts from the environment switch of the same meaning:
//! `MACBOX_METAL_FPS_OVERLAY`, `MACBOX_FRAME_HZ`, and for the compile wait
//! `MACBOX_GRAPHICS_BUDGET_MS`/`MACBOX_COMPUTE_BUDGET_MS`, which stay in
//! force while the wait is on its default. The picture settings start from
//! `MACBOX_SHARPNESS`, `MACBOX_SHADOW_LIFT` and `MACBOX_FIDELITYFX_METALFX`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// The frame rates the cap keys step through.
pub const CAPS: [u32; 8] = [15, 20, 24, 30, 40, 60, 90, 120];

/// The sharpness the netteté key steps through, in percent; after the last
/// one comes the title's own.
pub const SHARPNESS: [u32; 4] = [20, 40, 60, 80];

/// The sharpness value standing for "the title's own".
const TITLE: u32 = u32::MAX;

/// Shadow lift levels: off, soft, strong.
pub const LIFTS: u32 = 3;

/// The MetalFX upscaler modes the upscaler key steps through: temporal,
/// spatial, bilinear.
pub const UPSCALERS: u32 = 3;

/// How long a frame waits for a pipeline still compiling during play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileWait {
    /// The runtime's own adaptive budgets (and the environment's).
    Default,
    /// No wait: no compile stutter, objects appear once compiled.
    None,
    /// A long wait: fewer missing objects, longer stutters.
    Long,
}

impl CompileWait {
    /// The wait in milliseconds; `None` leaves the default budgets.
    pub fn millis(self) -> Option<u64> {
        match self {
            Self::Default => Option::None,
            Self::None => Some(0),
            Self::Long => Some(250),
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Default => Self::None,
            Self::None => Self::Long,
            Self::Long => Self::Default,
        }
    }
}

struct Controls {
    hud: AtomicBool,
    /// Frames a second; 0 keeps the title's own interval.
    cap: AtomicU32,
    wait: AtomicU32,
    /// Percent, or `TITLE`.
    sharpness: AtomicU32,
    lift: AtomicU32,
    /// The MetalFX upscaler mode: 0 temporal, 1 spatial, 2 bilinear.
    upscaler: AtomicU32,
    /// The untouched picture, to compare: the settings above are set aside.
    original: AtomicBool,
}

/// `MACBOX_SHARPNESS`: 0 to 1; anything else keeps the title's own.
fn parse_sharpness(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map_or(TITLE, |s| (s.min(1.0) * 100.0).round() as u32)
}

fn parse_lift(value: Option<&str>) -> u32 {
    value.and_then(|v| v.parse::<u32>().ok()).filter(|&l| l < LIFTS).unwrap_or(0)
}

/// `MACBOX_FIDELITYFX_METALFX`: the upscaler mode; anything else is temporal.
fn parse_upscaler(value: Option<&str>) -> u32 {
    match value.map(str::trim) {
        Some("spatial") => 1,
        Some("bilinear") => 2,
        _ => 0,
    }
}

fn next_sharpness(current: u32) -> u32 {
    if current == TITLE {
        return SHARPNESS[0];
    }
    SHARPNESS.iter().copied().find(|&s| s > current).unwrap_or(TITLE)
}

fn parse_cap(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|hz| (1..=1000).contains(hz))
        .unwrap_or(0)
}

fn controls() -> &'static Controls {
    static CONTROLS: OnceLock<Controls> = OnceLock::new();
    CONTROLS.get_or_init(|| Controls {
        hud: AtomicBool::new(std::env::var("MACBOX_METAL_FPS_OVERLAY").as_deref() != Ok("0")),
        cap: AtomicU32::new(parse_cap(std::env::var("MACBOX_FRAME_HZ").ok().as_deref())),
        wait: AtomicU32::new(CompileWait::Default as u32),
        sharpness: AtomicU32::new(parse_sharpness(std::env::var("MACBOX_SHARPNESS").ok().as_deref())),
        lift: AtomicU32::new(parse_lift(std::env::var("MACBOX_SHADOW_LIFT").ok().as_deref())),
        upscaler: AtomicU32::new(parse_upscaler(std::env::var("MACBOX_FIDELITYFX_METALFX").ok().as_deref())),
        original: AtomicBool::new(false),
    })
}

/// Whether the FPS/CPU/RAM overlay is shown.
pub fn hud() -> bool {
    controls().hud.load(Relaxed)
}

/// Shows or hides the overlay; returns whether it is now shown.
pub fn toggle_hud() -> bool {
    !controls().hud.fetch_xor(true, Relaxed)
}

/// The frame-rate cap set over the title's own, if any.
pub fn frame_cap() -> Option<u32> {
    Some(controls().cap.load(Relaxed)).filter(|&hz| hz != 0)
}

/// The next step above or below `current`; the last step stays.
fn stepped(current: u32, up: bool) -> u32 {
    let found = if up {
        CAPS.iter().copied().find(|&hz| hz > current)
    } else {
        CAPS.iter().copied().rev().find(|&hz| hz < current)
    };
    found.unwrap_or(if up { CAPS[CAPS.len() - 1] } else { CAPS[0] })
}

/// Raises or lowers the cap one step from the one in force (`title_hz` when
/// none is set); returns the new cap.
pub fn step_frame_cap(up: bool, title_hz: u32) -> u32 {
    let hz = stepped(frame_cap().unwrap_or(title_hz), up);
    controls().cap.store(hz, Relaxed);
    hz
}

/// Back to the title's own frame rate.
pub fn reset_frame_cap() {
    controls().cap.store(0, Relaxed);
}

pub fn compile_wait() -> CompileWait {
    match controls().wait.load(Relaxed) {
        1 => CompileWait::None,
        2 => CompileWait::Long,
        _ => CompileWait::Default,
    }
}

/// Default, no wait, long wait, default again; returns the new one.
pub fn cycle_compile_wait() -> CompileWait {
    let next = compile_wait().next();
    controls().wait.store(next as u32, Relaxed);
    next
}

/// Whether the picture is shown untouched.
pub fn original() -> bool {
    controls().original.load(Relaxed)
}

/// Switches between the untouched picture and the set one; returns whether it
/// is now untouched.
pub fn toggle_original() -> bool {
    !controls().original.fetch_xor(true, Relaxed)
}

/// The sharpness set over the title's own, in percent, if any.
pub fn sharpness_percent() -> Option<u32> {
    let s = controls().sharpness.load(Relaxed);
    (!original() && s != TITLE).then_some(s)
}

/// The next sharpness, leaving the untouched picture; `None` is the title's.
pub fn cycle_sharpness() -> Option<u32> {
    controls().original.store(false, Relaxed);
    let next = next_sharpness(controls().sharpness.load(Relaxed));
    controls().sharpness.store(next, Relaxed);
    sharpness_percent()
}

/// The shadow lift level in force; 0 is off.
pub fn shadow_lift() -> u32 {
    if original() { 0 } else { controls().lift.load(Relaxed) }
}

/// The next shadow lift level, leaving the untouched picture.
pub fn cycle_shadow_lift() -> u32 {
    controls().original.store(false, Relaxed);
    let next = (controls().lift.load(Relaxed) + 1) % LIFTS;
    controls().lift.store(next, Relaxed);
    next
}

/// The MetalFX upscaler mode in force: 0 temporal, 1 spatial, 2 bilinear.
pub fn upscaler_mode() -> u32 {
    controls().upscaler.load(Relaxed)
}

/// The next upscaler mode, leaving the untouched picture.
pub fn cycle_upscaler() -> u32 {
    controls().original.store(false, Relaxed);
    let next = (controls().upscaler.load(Relaxed) + 1) % UPSCALERS;
    controls().upscaler.store(next, Relaxed);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_steps_stop_at_both_ends() {
        assert_eq!(stepped(30, true), 40);
        assert_eq!(stepped(30, false), 24);
        assert_eq!(stepped(33, true), 40);
        assert_eq!(stepped(120, true), 120);
        assert_eq!(stepped(15, false), 15);
    }

    #[test]
    fn a_cap_from_the_environment_must_be_a_sane_rate() {
        assert_eq!(parse_cap(Some("60")), 60);
        for value in [Option::None, Some("0"), Some("x"), Some("100000")] {
            assert_eq!(parse_cap(value), 0);
        }
    }

    #[test]
    fn sharpness_cycles_through_the_title_value() {
        assert_eq!(next_sharpness(TITLE), 20);
        assert_eq!(next_sharpness(20), 40);
        assert_eq!(next_sharpness(50), 60);
        assert_eq!(next_sharpness(80), TITLE);
        assert_eq!(parse_sharpness(Some("0.4")), 40);
        assert_eq!(parse_sharpness(Some("3")), 100);
        for value in [Option::None, Some("-1"), Some("x"), Some("NaN")] {
            assert_eq!(parse_sharpness(value), TITLE);
        }
        assert_eq!(parse_lift(Some("2")), 2);
        assert_eq!(parse_lift(Some("9")), 0);
    }

    #[test]
    fn the_upscaler_mode_defaults_to_temporal() {
        assert_eq!(parse_upscaler(None), 0);
        assert_eq!(parse_upscaler(Some("temporal")), 0);
        assert_eq!(parse_upscaler(Some("spatial")), 1);
        assert_eq!(parse_upscaler(Some("bilinear")), 2);
        assert_eq!(parse_upscaler(Some("x")), 0);
    }

    #[test]
    fn the_compile_wait_cycles() {
        assert_eq!(CompileWait::Default.next(), CompileWait::None);
        assert_eq!(CompileWait::None.next(), CompileWait::Long);
        assert_eq!(CompileWait::Long.next(), CompileWait::Default);
        assert_eq!(CompileWait::None.millis(), Some(0));
    }
}
