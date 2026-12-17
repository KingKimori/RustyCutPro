use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticPattern {
    /// Crisp alignment tick when snapping to clip edges, markers, or playhead
    Alignment,
    /// Firm tactile click (blade cut, detach audio, tool action)
    Generic,
    /// Clear milestone tick (scrubbing across clip boundaries)
    LevelChange,
    /// Ultra-crisp Apple Watch Digital Crown style tick per frame while scrubbing
    CrownTick,
}

static LAST_HAPTIC_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Triggers native haptic feedback on supported hardware (e.g. macOS Force Touch trackpad)
/// with built-in rate limiting so rapid scrubbing never buzzes continuously.
/// Gracefully no-ops on systems without haptic hardware (Linux/Windows desktops).
pub fn trigger(pattern: HapticPattern) {
    let now = now_ms();
    let prev = LAST_HAPTIC_MS.load(Ordering::Relaxed);
    let min_gap_ms = match pattern {
        HapticPattern::CrownTick => 55,
        HapticPattern::Generic => 50,
        HapticPattern::Alignment => 65,
        HapticPattern::LevelChange => 80,
    };
    if now.saturating_sub(prev) < min_gap_ms {
        return;
    }
    LAST_HAPTIC_MS.store(now, Ordering::Relaxed);

    #[cfg(target_os = "macos")]
    {
        // Always invoke NSHapticFeedbackManager on the calling (main UI) thread
        macos::perform_haptic(pattern);
    }

    #[cfg(not(target_os = "macos"))]
    let _ = pattern;
}

#[cfg(target_os = "macos")]
mod macos {
    use super::HapticPattern;
    use std::ffi::c_void;

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const i8) -> *mut c_void;
        fn sel_registerName(name: *const i8) -> *mut c_void;
        fn objc_msgSend();
    }

    pub fn perform_haptic(pattern: HapticPattern) {
        unsafe {
            let cls = objc_getClass(b"NSHapticFeedbackManager\0".as_ptr() as *const i8);
            if cls.is_null() {
                return;
            }
            let sel_default = sel_registerName(b"defaultPerformer\0".as_ptr() as *const i8);
            let msg_default: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const c_void);
            let performer = msg_default(cls, sel_default);
            if performer.is_null() {
                return;
            }

            let sel_perform = sel_registerName(
                b"performFeedbackPattern:performanceTime:\0".as_ptr() as *const i8,
            );
            let msg_perform: unsafe extern "C" fn(*mut c_void, *mut c_void, isize, usize) =
                std::mem::transmute(objc_msgSend as *const c_void);

            // NSHapticFeedbackPattern: Generic = 0 (firmest), Alignment = 1 (crisp detent), LevelChange = 2
            let pat_val: isize = match pattern {
                HapticPattern::Generic => 0,
                HapticPattern::Alignment => 0,
                HapticPattern::LevelChange => 1,
                HapticPattern::CrownTick => 1,
            };
            // NSHapticFeedbackPerformanceTimeNow = 1
            msg_perform(performer, sel_perform, pat_val, 1);
        }
    }
}
