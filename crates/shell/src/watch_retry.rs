//! Retry deadlines in milliseconds on the UI thread's monotonic clock.

use std::cell::Cell;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

const INITIAL_DELAY: u64 = 2_000;
const MAX_DELAY: u64 = 60_000;
const LOCK_DELAY: u64 = 250;
const LOCK_ATTEMPTS: u8 = 3;

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Config,
    PinFolder,
    Taskband,
}

impl Source {
    pub(crate) const ALL: [Self; 3] = [Self::Config, Self::PinFolder, Self::Taskband];
}

#[derive(Clone, Copy)]
struct Pending {
    at: u64,
    delay: u64,
}

#[derive(Default)]
pub(crate) struct Schedule {
    watches: [Option<Pending>; 3],
    startup_read: Option<(u64, u8)>,
}

impl Schedule {
    pub(crate) fn watch_failed(&mut self, source: Source, now: u64) {
        let pending = &mut self.watches[source as usize];
        let delay = pending.map_or(INITIAL_DELAY, |p| (p.delay * 2).min(MAX_DELAY));
        *pending = Some(Pending { at: now + delay, delay });
    }

    pub(crate) fn watch_armed(&mut self, source: Source) {
        self.watches[source as usize] = None;
    }

    pub(crate) fn watch_due(&self, source: Source, now: u64) -> bool {
        self.watches[source as usize].is_some_and(|p| p.at <= now)
    }

    pub(crate) fn startup_locked(&mut self, now: u64) {
        self.startup_read = Some((now + LOCK_DELAY, LOCK_ATTEMPTS));
    }

    pub(crate) fn startup_read_finished(&mut self) {
        self.startup_read = None;
    }

    /// Consume one attempt. A readable file or a non-lock error cancels any remaining attempts.
    pub(crate) fn take_startup_attempt(&mut self, now: u64) -> bool {
        let Some((at, remaining)) = self.startup_read else { return false };
        if at > now {
            return false;
        }
        self.startup_read = (remaining > 1).then_some((now + LOCK_DELAY, remaining - 1));
        true
    }

    pub(crate) fn next_deadline(&self) -> Option<u64> {
        self.watches.iter().flatten().map(|p| p.at).chain(self.startup_read.map(|(at, _)| at)).min()
    }
}

const TIMER: usize = 2;
thread_local! {
    static ARMED_FOR: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Keep one bar timer for the earliest pending retry.
pub(crate) fn sync_timer(hwnd: HWND, deadline: Option<u64>) {
    ARMED_FOR.with(|armed| {
        if armed.get() == deadline {
            return;
        }
        // SAFETY: this timer ID belongs to recovery on the bar's UI thread. On
        // shutdown the window may already be gone, in which case KillTimer fails harmlessly.
        unsafe {
            if armed.replace(None).is_some() {
                let _ = KillTimer(Some(hwnd), TIMER);
            }
            if let Some(at) = deadline {
                let delay = at.saturating_sub(GetTickCount64()).max(1) as u32;
                if SetTimer(Some(hwnd), TIMER, delay, Some(timer_fired)) != 0 {
                    armed.set(deadline);
                }
            }
        }
    });
}

unsafe extern "system" fn timer_fired(hwnd: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: DispatchMessage invokes this for the bar's timer. Stop it even in a
    // nested message loop; the outer loop owns the watches and performs the retry.
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
    }
    ARMED_FOR.with(|armed| armed.set(None));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_watches_need_no_timer_and_success_resets_delay() {
        let mut s = Schedule::default();
        assert_eq!(s.next_deadline(), None);
        s.watch_failed(Source::Config, 10);
        assert_eq!(s.next_deadline(), Some(2_010));
        assert!(!s.watch_due(Source::Config, 2_009));
        assert!(s.watch_due(Source::Config, 2_010));
        s.watch_failed(Source::Config, 2_010);
        assert_eq!(s.next_deadline(), Some(6_010));
        s.watch_armed(Source::Config);
        assert_eq!(s.next_deadline(), None);
        s.watch_failed(Source::Config, 7_000);
        assert_eq!(s.next_deadline(), Some(9_000));
    }

    #[test]
    fn watches_back_off_independently_and_cap_at_one_minute() {
        let mut s = Schedule::default();
        let mut now = 0;
        for delay in [2_000, 4_000, 8_000, 16_000, 32_000, 60_000, 60_000] {
            s.watch_failed(Source::PinFolder, now);
            assert_eq!(s.next_deadline(), Some(now + delay));
            s.watch_failed(Source::Taskband, now + 1);
            assert!(!s.watch_due(Source::Taskband, now + 2_000));
            s.watch_armed(Source::Taskband);
            now += delay;
        }
    }

    #[test]
    fn lock_attempts_share_the_timer_and_stop_after_three() {
        let mut s = Schedule::default();
        s.watch_failed(Source::Config, 0);
        s.startup_locked(0);
        for at in [250, 500, 750] {
            assert_eq!(s.next_deadline(), Some(at));
            assert!(!s.take_startup_attempt(at - 1));
            assert!(s.take_startup_attempt(at));
        }
        assert!(!s.take_startup_attempt(1_000));
        assert_eq!(s.next_deadline(), Some(2_000));
        s.watch_armed(Source::Config);
        assert_eq!(s.next_deadline(), None);
    }

    #[test]
    fn finishing_the_read_cancels_pending_attempts() {
        let mut s = Schedule::default();
        s.startup_locked(0);
        assert!(s.take_startup_attempt(250));
        s.startup_read_finished();
        assert_eq!(s.next_deadline(), None);
        assert!(!s.take_startup_attempt(500));
    }
}
