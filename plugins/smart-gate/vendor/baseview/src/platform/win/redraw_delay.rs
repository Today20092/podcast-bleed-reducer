//! Preserve the delay carried by BV_REQUEST_REDRAW instead of turning timers into an idle loop.
pub(crate) fn redraw_delay(milliseconds: usize) -> Option<std::time::Duration> {
    (milliseconds != 0).then(|| std::time::Duration::from_millis(milliseconds as u64))
}

pub(crate) fn earlier_deadline(
    pending: Option<std::time::Instant>,
    candidate: std::time::Instant,
) -> bool {
    pending.is_none_or(|current| candidate < current)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immediate_and_delayed_wakes_stay_distinct() {
        assert_eq!(redraw_delay(0), None);
        assert_eq!(redraw_delay(16), Some(std::time::Duration::from_millis(16)));
        assert_eq!(
            redraw_delay(250),
            Some(std::time::Duration::from_millis(250))
        );
    }
    #[test]
    fn later_idle_polls_cannot_multiply_pending_wakes() {
        let now = std::time::Instant::now();
        let first = now + std::time::Duration::from_millis(250);
        assert!(earlier_deadline(None, first));
        for milliseconds in 251..1000 {
            assert!(!earlier_deadline(
                Some(first),
                now + std::time::Duration::from_millis(milliseconds)
            ));
        }
        assert!(
            earlier_deadline(Some(first), now + std::time::Duration::from_millis(100)),
            "an earlier tooltip/animation must preempt idle polling"
        );
        assert!(
            earlier_deadline(None, first),
            "immediate redraw or timer delivery clears the pending deadline"
        );
    }
}
