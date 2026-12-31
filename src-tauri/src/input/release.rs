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
        v_held: bool,
    ) -> Decision {
        if !current || (!active && !open) {
            return Decision::Stop;
        }
        // 每 40 ms 采样一次。点击粘贴后 SendInput 会让系统暂时报告全部松开。
        // 此时优先等实际 V 抬起。若抬起丢失，连续空闲超过首次键盘重复延迟后再清理。
        let threshold = if !open && v_held { 32 } else { 3 };
        if !released {
            self.released_samples = 0;
        } else {
            self.released_samples += 1;
            if self.released_samples >= threshold {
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
            assert_eq!(watch.poll(true, true, true, true, true), expected);
        }
    }

    #[test]
    fn held_key_restarts_release_window() {
        let mut watch = ReleaseWatch::default();
        for released in [true, true, false, true, true] {
            assert_eq!(watch.poll(true, true, true, released, true), Wait);
        }
        assert_eq!(watch.poll(true, true, true, true, true), Reset);
    }

    #[test]
    fn cancelled_or_superseded_watch_stops() {
        for (current, active, open) in [(true, false, false), (false, true, true)] {
            let mut watch = ReleaseWatch::default();
            watch.poll(true, true, true, true, true);
            watch.poll(true, true, true, true, true);
            assert_eq!(watch.poll(current, active, open, true, false), Stop);
        }
    }

    #[test]
    fn closed_panel_clears_stale_combo_without_second_paste() {
        let panel = AtomicBool::new(true);
        assert!(take_confirmation(&panel));
        let mut watch = ReleaseWatch::default();
        for expected in [Wait, Wait, Reset] {
            assert_eq!(watch.poll(true, true, false, true, false), expected);
        }
        assert!(!take_confirmation(&panel));
    }

    #[test]
    fn injected_key_up_does_not_end_a_held_v_after_click() {
        let mut watch = ReleaseWatch::default();
        for _ in 0..5 {
            for _ in 0..25 {
                assert_eq!(watch.poll(true, true, false, true, true), Wait);
            }
            assert_eq!(watch.poll(true, true, false, false, true), Wait);
        }
        for _ in 0..31 {
            assert_eq!(watch.poll(true, true, false, true, true), Wait);
        }
        assert_eq!(watch.poll(true, true, false, true, true), Reset);
    }
}
