//! Ported from `src/ports/clock.ts` at sha256:f985dde4b4a4, held to its vectors.
//! Time, the only way the crate sees it: no `SystemTime`, no sleeping in the crate. A host passes
//! the real clock; a test passes a fixed one and moves time by hand.

use super::{BoxFuture, Signal};

/// What cancels a timer set with [`Clock::set_timer`].
pub type CancelTimer = Box<dyn FnOnce() + Send>;

/// The host's clock: `now` and `set_timer` answer at once, as the TypeScript's do.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now(&self) -> f64;
    /// Runs `fire` once after `ms`; the answer cancels it.
    fn set_timer(&self, fire: Box<dyn FnOnce() + Send>, ms: f64) -> CancelTimer;
    /// Resolves after `ms`, or early with `Err` carrying the abort when `signal` aborts first.
    fn sleep<'a>(
        &'a self,
        ms: f64,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Result<(), String>>;
}
