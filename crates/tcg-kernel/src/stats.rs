//! Work counters for instrumentation: how often the expensive operations run. Relaxed atomic
//! increments (cheap enough to stay on); a host reads them, e.g. a watcher thread printing what
//! grew each second (`tcg_play::trace`), to see where a slow run spends its time.

use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub struct Counter(AtomicU64);

impl Counter {
    pub const fn new() -> Counter {
        Counter(AtomicU64::new(0))
    }
    #[inline]
    pub fn bump(&self) {
        self.0.fetch_add(1, Relaxed);
    }
    pub fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
}

impl Default for Counter {
    fn default() -> Self {
        Counter::new()
    }
}

/// `Game::respond` calls.
pub static RESPOND: Counter = Counter::new();
/// `Game::legal` calls.
pub static LEGAL: Counter = Counter::new();
/// Full projections (613: the layer system over the whole game).
pub static PROJECT: Counter = Counter::new();
/// `Game::chars` calls (one object's characteristics).
pub static CHARS: Counter = Counter::new();

/// Every kernel counter, by name.
pub fn snapshot() -> [(&'static str, u64); 4] {
    [("respond", RESPOND.get()), ("legal", LEGAL.get()), ("project", PROJECT.get()), ("chars", CHARS.get())]
}
