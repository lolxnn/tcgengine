//! Instrumentation: with `TCG_TRACE=1`, a watcher thread prints every second which work counters
//! grew (the kernel's and the session's) and what the session is doing, so a slow or stuck run
//! says where it is. Off (and free but for relaxed counter increments) otherwise.

use std::sync::{Mutex, OnceLock};
use tcg_kernel::stats::Counter;

/// `Session::command` calls.
pub static COMMAND: Counter = Counter::new();
/// Iterations of `Session::auto`'s loop (auto-pay, then auto-pass).
pub static AUTO_ITER: Counter = Counter::new();
/// Answers auto-pay gives.
pub static AUTO_PAY: Counter = Counter::new();
/// Auto-pay choices computed (`pay_pick`, lookahead's inner ones included).
pub static PAY_PICK: Counter = Counter::new();
/// Copies of the game made to try something (auto-pay's probes and lookahead).
pub static COPY: Counter = Counter::new();

static DOING: Mutex<String> = Mutex::new(String::new());

pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("TCG_TRACE").is_ok_and(|v| !v.is_empty() && v != "0"))
}

/// Record what the session is doing now (computed only when tracing).
pub fn doing(what: impl FnOnce() -> String) {
    if enabled()
        && let Ok(mut d) = DOING.lock()
    {
        *d = what();
    }
}

fn snapshot() -> Vec<(&'static str, u64)> {
    let mut v: Vec<(&'static str, u64)> = tcg_kernel::stats::snapshot().to_vec();
    v.extend([
        ("command", COMMAND.get()),
        ("auto_iter", AUTO_ITER.get()),
        ("auto_pay", AUTO_PAY.get()),
        ("pay_pick", PAY_PICK.get()),
        ("copy", COPY.get()),
    ]);
    v
}

/// Start the watcher (once, when tracing): every second, the counters that grew and the
/// session's current activity, on stderr.
pub fn watch() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if !enabled() || STARTED.get().is_some() {
        return;
    }
    let _ = STARTED.set(());
    let _ = std::thread::Builder::new().name("tcg-trace".into()).spawn(|| {
        let start = std::time::Instant::now();
        let mut last = snapshot();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = snapshot();
            let grew: Vec<String> = now
                .iter()
                .zip(&last)
                .filter(|(a, b)| a.1 > b.1)
                .map(|(a, b)| format!("{} +{}", a.0, a.1 - b.1))
                .collect();
            let doing = DOING.lock().map(|d| d.clone()).unwrap_or_default();
            eprintln!("[trace {:>3}s] {} | {}", start.elapsed().as_secs(), grew.join(", "), doing);
            last = now;
        }
    });
}
