use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Stop,
    Wait,
    Reset,
}

#[derive(Default)]
pub(super) struct ReleaseWatch {
    released_samples: u8,
}

impl ReleaseWatch {
    pub(super) fn poll(
        &mut self,
        current: bool,
        active: bool,
        open: bool,
        released: bool,
    ) -> Decision {
        if !current || (!active && !open) {
            return Decision::Stop;
        }
        // ShowPanel 已确认按下过 V。每 40 ms 采样一次，三次连续松开跨越 80 ms。
        if !released {
            self.released_samples = 0;
        } else {
            self.released_samples += 1;
            if self.released_samples == 3 {
                return Decision::Reset;
            }
        }
        Decision::Wait
    }
}

pub(super) fn take_confirmation(panel_open: &AtomicBool) -> bool {
    panel_open.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::Decision::*;
    use super::*;

    #[test]
    fn released_before_first_poll() {
        let mut watch = ReleaseWatch::default();
        for expected in [Wait, Wait, Reset] {
            assert_eq!(watch.poll(true, true, true, true), expected);
        }
    }

    #[test]
    fn held_key_restarts_release_window() {
        let mut watch = ReleaseWatch::default();
        for released in [true, true, false, true, true] {
            assert_eq!(watch.poll(true, true, true, released), Wait);
        }
        assert_eq!(watch.poll(true, true, true, true), Reset);
    }

    #[test]
    fn cancelled_or_superseded_watch_stops() {
        for (current, active, open) in [(true, false, false), (false, true, true)] {
            let mut watch = ReleaseWatch::default();
            watch.poll(true, true, true, true);
            watch.poll(true, true, true, true);
            assert_eq!(watch.poll(current, active, open, true), Stop);
        }
    }

    #[test]
    fn closed_panel_clears_stale_combo_without_second_paste() {
        let panel = AtomicBool::new(true);
        assert!(take_confirmation(&panel));
        let mut watch = ReleaseWatch::default();
        for expected in [Wait, Wait, Reset] {
            assert_eq!(watch.poll(true, true, false, true), expected);
        }
        assert!(!take_confirmation(&panel));
    }
}
