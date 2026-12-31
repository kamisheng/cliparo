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
        released: bool,
        pending_v: bool,
    ) -> Decision {
        if !current || !active {
            return Decision::Stop;
        }
        // 每 40 ms 采样一次。SendInput 或吞键会让系统暂时报告全部松开。
        // V 状态不可靠时，优先等待抬起事件，空闲超过首次键盘重复延迟后再兜底。
        let threshold = if pending_v { 32 } else { 3 };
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
            assert_eq!(watch.poll(true, true, true, false), expected);
        }
    }

    #[test]
    fn held_key_restarts_release_window() {
        let mut watch = ReleaseWatch::default();
        for released in [true, true, false, true, true] {
            assert_eq!(watch.poll(true, true, released, false), Wait);
        }
        assert_eq!(watch.poll(true, true, true, false), Reset);
    }

    #[test]
    fn cancelled_or_superseded_watch_stops() {
        for (current, active) in [(true, false), (false, true)] {
            let mut watch = ReleaseWatch::default();
            watch.poll(true, true, true, false);
            watch.poll(true, true, true, false);
            assert_eq!(watch.poll(current, active, true, false), Stop);
        }
    }

    #[test]
    fn closed_panel_clears_stale_combo_without_second_paste() {
        let panel = AtomicBool::new(true);
        assert!(take_confirmation(&panel));
        let mut watch = ReleaseWatch::default();
        for expected in [Wait, Wait, Reset] {
            assert_eq!(watch.poll(true, true, true, false), expected);
        }
        assert!(!take_confirmation(&panel));
    }

    #[test]
    fn shift_up_alone_does_not_confirm_before_v_repeat() {
        let mut watch = ReleaseWatch::default();
        for _ in 0..25 {
            assert_eq!(watch.poll(true, true, true, true), Wait);
        }
        assert_eq!(watch.poll(true, true, false, false), Wait);
        for expected in [Wait, Wait, Reset] {
            assert_eq!(watch.poll(true, true, true, false), expected);
        }
    }

    #[test]
    fn injected_key_up_does_not_end_a_held_v_after_click() {
        let mut watch = ReleaseWatch::default();
        for _ in 0..5 {
            for _ in 0..25 {
                assert_eq!(watch.poll(true, true, true, true), Wait);
            }
            assert_eq!(watch.poll(true, true, false, true), Wait);
        }
        for _ in 0..31 {
            assert_eq!(watch.poll(true, true, true, true), Wait);
        }
        assert_eq!(watch.poll(true, true, true, true), Reset);
    }
}
