//! Shared handle types and the Android log sink. Keep this crate
//! dependency-free.

/// Opaque resource id. Mirrors Godot's RID (u64).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rid(pub u64);

impl Rid {
    pub const INVALID: Rid = Rid(0);
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

type LogFn = fn(&str);
static LOG_SINK: std::sync::Mutex<Option<LogFn>> = std::sync::Mutex::new(None);

/// Install the process-wide log sink. Only the first install wins; later
/// calls return false and leave the existing sink in place.
pub fn install_log_sink(f: LogFn) -> bool {
    let mut sink = LOG_SINK.lock().unwrap_or_else(|e| e.into_inner());
    if sink.is_some() {
        return false;
    }
    *sink = Some(f);
    true
}

/// Route a message to the installed sink (no-op when none is installed).
pub fn log(msg: &str) {
    let sink = LOG_SINK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(f) = *sink {
        f(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static HITS: AtomicUsize = AtomicUsize::new(0);

    fn sink(_msg: &str) {
        HITS.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn log_sink_single_install() {
        assert!(install_log_sink(sink), "first install wins");
        assert!(!install_log_sink(sink), "second install is refused");
        log("hello");
        assert!(HITS.load(Ordering::SeqCst) >= 1);
    }

    #[test]
    fn rid_validity() {
        assert!(!Rid::INVALID.is_valid());
        assert!(Rid(1).is_valid());
    }
}
