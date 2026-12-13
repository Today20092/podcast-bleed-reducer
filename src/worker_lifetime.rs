//! Cancellation requests do not acknowledge worker exit. Close waits for the actual thread.
use std::sync::atomic::{AtomicUsize, Ordering};
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire) != 0
}
pub(crate) fn spawn<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<T>> {
    ACTIVE.fetch_add(1, Ordering::AcqRel);
    struct Finished;
    impl Drop for Finished {
        fn drop(&mut self) {
            ACTIVE.fetch_sub(1, Ordering::AcqRel);
        }
    }
    let finished = Finished;
    spawn_untracked(name, move || {
        let _finished = finished;
        work()
    })
}

// Playback has its own cancel/join owner, and a link opener can wait on another program:
// neither may block an ordinary close.
pub(crate) fn spawn_untracked<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<T>> {
    #[cfg(test)]
    if FAIL_NEXT_SPAWN.with(|fail| fail.replace(false)) {
        return Err(std::io::Error::other("injected thread-start failure"));
    }
    std::thread::Builder::new().name(name.into()).spawn(work)
}

#[cfg(test)]
thread_local! {
    static FAIL_NEXT_SPAWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn fail_next_spawn() {
    FAIL_NEXT_SPAWN.with(|fail| fail.set(true));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool, mpsc};

    struct Released(Arc<AtomicBool>);
    impl Drop for Released {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[test]
    fn worker_start_failure_releases_captured_work_without_running_it() {
        let released = Arc::new(AtomicBool::new(false));
        let owned = Released(Arc::clone(&released));
        let (sender, receiver) = mpsc::channel();
        fail_next_spawn();
        let result = spawn("test", move || {
            let _owned = owned;
            let _ = sender.send(());
        });
        assert!(result.is_err());
        assert!(released.load(Ordering::Acquire));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn registered_workers_hold_owned_work_until_completion_or_unwinding() {
        const CHILD: &str = "CLEANSLATE_WORKER_LIFETIME_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "worker_lifetime::tests::registered_workers_hold_owned_work_until_completion_or_unwinding",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "isolated worker lifetime check failed:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        assert!(!active());
        fail_next_spawn();
        assert!(spawn("test", || {}).is_err());
        assert!(!active(), "a failed start must not keep close busy");
        for panic in [false, true] {
            let released = Arc::new(AtomicBool::new(false));
            let owned = Released(Arc::clone(&released));
            let (ready, started) = mpsc::channel();
            let (finish, finished) = mpsc::channel();
            let worker = spawn("test", move || {
                let _owned = owned;
                ready.send(()).unwrap();
                finished.recv().unwrap();
                assert!(!panic, "injected worker panic");
            })
            .unwrap();
            started.recv().unwrap();
            assert!(active(), "close must wait while the worker still owns work");
            assert!(!released.load(Ordering::Acquire));
            finish.send(()).unwrap();
            assert_eq!(worker.join().is_err(), panic);
            assert!(!active(), "a finished worker must release its registration");
            assert!(released.load(Ordering::Acquire));
        }
        // A link opener that never returns must not keep close busy.
        let (name, named) = mpsc::channel();
        let (finish, finished) = mpsc::channel::<()>();
        let opener = spawn_untracked("cleanslate-link", move || {
            name.send(std::thread::current().name().map(str::to_owned))
                .unwrap();
            let _ = finished.recv();
        })
        .unwrap();
        assert_eq!(named.recv().unwrap().as_deref(), Some("cleanslate-link"));
        assert!(!active());
        drop(finish);
        opener.join().unwrap();
    }
}
