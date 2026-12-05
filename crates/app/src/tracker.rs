//! Which filter request is current and whether a slow one is showing (plan 4.2). Plain data so
//! the sequences that drive the dimming can be tested without a window.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Generation counter plus the "slow filter running" flag the table dimming reads.
#[derive(Debug, Default)]
pub struct FilterTracker {
    generation: u64,
    /// The newest generation whose scan has finished; its slow timer may still fire.
    finished: u64,
    slow: bool,
    /// Stops the scan of the newest request; a newer request or a new dataset sets it (F2).
    cancel: Arc<AtomicBool>,
}

impl FilterTracker {
    /// A new request; every earlier one is stale from now on.
    pub fn request(&mut self) -> u64 {
        self.cancel_running();
        self.generation += 1;
        self.generation
    }

    /// The cancel flag the scan of the newest request must watch.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Stops the running scan, whose result would be stale, and arms a fresh flag.
    fn cancel_running(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
    }

    /// True while `generation` is the newest request.
    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// The scan of `generation` is still running after the slow threshold.
    pub fn mark_slow(&mut self, generation: u64) {
        if self.is_current(generation) && self.finished != generation {
            self.slow = true;
        }
    }

    /// The request produced an invalid form, so no scan will answer it: nothing is slow now.
    pub fn invalid(&mut self) {
        self.slow = false;
    }

    /// A scan for `generation` finished. Returns whether its result is to be shown; a stale
    /// result is dropped and leaves the flag alone (a newer scan may own it).
    pub fn finish(&mut self, generation: u64) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        self.finished = generation;
        self.slow = false;
        true
    }

    /// A new dataset replaces the view; pending requests are void.
    pub fn reset(&mut self) {
        self.cancel_running();
        self.generation += 1;
        self.slow = false;
    }

    /// Whether the table is dimmed and the status bar says "Filtering".
    pub fn is_slow(&self) -> bool {
        self.slow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_input_after_a_slow_scan_clears_the_dimming() {
        // Audit 7 F1: slow scan running, then an invalid form, then the stale result arrives.
        let mut t = FilterTracker::default();
        let scan = t.request();
        t.mark_slow(scan);
        assert!(t.is_slow());
        let _bad_input = t.request();
        t.invalid();
        assert!(!t.finish(scan), "the old result is stale");
        assert!(!t.is_slow());
    }

    #[test]
    fn a_stale_result_does_not_clear_the_flag_of_a_newer_slow_scan() {
        let mut t = FilterTracker::default();
        let old = t.request();
        let new = t.request();
        t.mark_slow(new);
        assert!(!t.finish(old));
        assert!(t.is_slow());
        assert!(t.finish(new));
        assert!(!t.is_slow());
    }

    #[test]
    fn the_slow_timer_of_a_finished_scan_does_not_set_the_flag() {
        // Window run on 1M rows: a scan under 150 ms finished, then its timer fired and left
        // "Filtering" on for good.
        let mut t = FilterTracker::default();
        let scan = t.request();
        assert!(t.finish(scan));
        t.mark_slow(scan);
        assert!(!t.is_slow());
    }

    #[test]
    fn a_newer_request_cancels_the_older_scan_and_not_its_own() {
        // F2: the older scan must stop; the newer one must keep running.
        let mut t = FilterTracker::default();
        t.request();
        let older = t.cancel_flag();
        t.request();
        let newer = t.cancel_flag();
        assert!(older.load(Ordering::Relaxed));
        assert!(!newer.load(Ordering::Relaxed));
    }

    #[test]
    fn a_new_dataset_cancels_the_running_scan() {
        let mut t = FilterTracker::default();
        t.request();
        let running = t.cancel_flag();
        t.reset();
        assert!(running.load(Ordering::Relaxed));
        assert!(!t.cancel_flag().load(Ordering::Relaxed));
    }

    #[test]
    fn a_slow_mark_for_a_stale_request_is_ignored() {
        let mut t = FilterTracker::default();
        let old = t.request();
        t.request();
        t.mark_slow(old);
        assert!(!t.is_slow());
    }
}
