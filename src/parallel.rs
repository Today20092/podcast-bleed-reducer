//! Bounded fan-out of independent blocking work, such as one job per track.
use crate::RenderBlocker;
use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// Runs `job` on at most one thread per core and returns results in input order.
///
/// Jobs start in input order and none start after a failure, so the error returned is always the
/// failure of the earliest job. A panicking job panics the caller.
pub(crate) fn try_map<T: Send, R: Send>(
    items: impl IntoIterator<Item = T, IntoIter: ExactSizeIterator + Send>,
    job: impl Fn(T) -> Result<R, RenderBlocker> + Sync,
) -> Result<Vec<R>, RenderBlocker> {
    let items = items.into_iter();
    let count = items.len();
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(count);
    if workers <= 1 {
        return items.map(job).collect();
    }
    let queue = Mutex::new(items.enumerate());
    let failed = AtomicBool::new(false);
    let results = Mutex::new((0..count).map(|_| None).collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while !failed.load(Ordering::Relaxed) {
                    // Jobs run outside both locks, so a job panic cannot leave either inconsistent.
                    let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                    let Some((index, item)) = next else { break };
                    let result = job(item);
                    if result.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                    results.lock().unwrap_or_else(PoisonError::into_inner)[index] = Some(result);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .into_iter()
        .flatten()
        .collect()
}

/// The result of a scoped worker. A panic there continues here.
pub(crate) fn finish<T>(
    worker: std::thread::ScopedJoinHandle<'_, Result<T, RenderBlocker>>,
) -> Result<T, RenderBlocker> {
    worker
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_input_order_and_the_earliest_failure_wins() {
        let delayed = |n: u64| {
            std::thread::sleep(std::time::Duration::from_millis(20 - 5 * n.min(4)));
            n
        };
        assert_eq!(
            try_map([0, 1, 2, 3], |n| Ok(delayed(n) * 2)).unwrap(),
            [0, 2, 4, 6]
        );
        assert_eq!(try_map([0_u64; 0], Ok).unwrap(), Vec::<u64>::new());
        let error = try_map([0, 1, 2, 3], |n| match delayed(n) {
            0 => Ok(0),
            n => Err(RenderBlocker(n.to_string())),
        })
        .unwrap_err();
        assert_eq!(error.0, "1");
    }
}
