use crate::wallframe::ipc::proto::PointerMotion;
use crate::wallframe::scheduler::DisplayId;

/// A renderer can be shared by several outputs. A late leave from the old
/// output must not clear a pointer that has already entered another output.
#[derive(Default)]
pub(super) struct Focus {
    display: Option<DisplayId>,
    timestamp_us: u64,
}

impl Focus {
    pub(super) fn update(&mut self, display: DisplayId, event: &PointerMotion) -> bool {
        if event.timestamp_us != 0 && event.timestamp_us < self.timestamp_us {
            return false;
        }
        // (-1, -1) is the leave marker; other negative positions are real, past the picture's edge in an infinite drag
        if event.x == -1.0 && event.y == -1.0 {
            if self.display != Some(display) {
                return false;
            }
            self.display = None;
        } else {
            self.display = Some(display);
        }
        self.timestamp_us = self.timestamp_us.max(event.timestamp_us);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motion(x: f32, y: f32, timestamp_us: u64) -> PointerMotion {
        PointerMotion {
            x,
            y,
            timestamp_us,
            modifiers: 0,
        }
    }

    // An infinite drag reports positions past the picture's edges, which the wallpaper sees as texture
    // coordinates below zero. Only the exact (-1, -1) marker is a leave: reading any negative coordinate as one
    // dropped every motion after the first below zero, and the drag stopped until the pointer was back inside.
    #[test]
    fn positions_below_zero_are_not_a_leave() {
        let mut focus = Focus::default();
        assert!(focus.update(1, &motion(10.0, 20.0, 1)));
        assert!(focus.update(1, &motion(-9.0, 20.0, 2)));
        assert!(focus.update(1, &motion(-12.0, 21.0, 3)));
        assert!(focus.update(1, &motion(-400.0, 22.0, 4)));
        assert!(focus.update(1, &motion(30.0, -15.0, 5)));
        assert!(focus.update(1, &motion(30.0, -200.0, 6)));
        assert!(focus.update(1, &motion(40.0, 50.0, 7)));
    }

    #[test]
    fn the_leave_marker_still_leaves_and_late_leaves_are_ignored() {
        let mut focus = Focus::default();
        assert!(focus.update(1, &motion(10.0, 20.0, 1)));
        // another output's late leave does not clear this one's pointer
        assert!(!focus.update(2, &motion(-1.0, -1.0, 2)));
        assert!(focus.update(1, &motion(11.0, 20.0, 3)));
        // this output's own leave goes through once, a repeat is dropped
        assert!(focus.update(1, &motion(-1.0, -1.0, 4)));
        assert!(!focus.update(1, &motion(-1.0, -1.0, 5)));
        // entering another output works again
        assert!(focus.update(2, &motion(5.0, 5.0, 6)));
    }

    #[test]
    fn stale_motion_is_dropped() {
        let mut focus = Focus::default();
        assert!(focus.update(1, &motion(10.0, 20.0, 10)));
        assert!(!focus.update(1, &motion(-5.0, 20.0, 9)));
    }
}
