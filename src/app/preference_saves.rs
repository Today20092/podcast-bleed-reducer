//! Background saves of `preferences.json`.
type Save = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// Writes preference changes in order, one at a time, away from the window thread.
/// Every change rewrites the same file, so two saves must never overlap.
#[derive(Default)]
pub(super) struct PreferenceSaves {
    waiting: std::collections::VecDeque<Save>,
    running: Option<std::thread::JoinHandle<Result<(), String>>>,
}

impl PreferenceSaves {
    pub(super) fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// Queue a save. Like `collect`, returns a failure to show.
    pub(super) fn push(
        &mut self,
        save: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Option<String> {
        self.waiting.push_back(Box::new(save));
        self.start_next()
    }

    fn start_next(&mut self) -> Option<String> {
        let mut failure = None;
        while self.running.is_none()
            && let Some(save) = self.waiting.pop_front()
        {
            match crate::worker_lifetime::spawn("cleanslate-preferences", save) {
                Ok(worker) => self.running = Some(worker),
                Err(error) => failure = Some(format!("Could not save preferences. {error}")),
            }
        }
        failure
    }

    /// Take finished saves and start the next one. With `wait`, return when all are written.
    pub(super) fn collect(&mut self, wait: bool) -> Option<String> {
        let mut failure = None;
        while let Some(worker) = self.running.take_if(|worker| wait || worker.is_finished()) {
            let result = worker
                .join()
                .unwrap_or_else(|_| Err("Could not save preferences. The save stopped.".into()));
            failure = result.err().or(failure);
            failure = self.start_next().or(failure);
        }
        failure
    }
}
