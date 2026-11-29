//! Ported from `src/ports/environment.ts` at sha256:05cd4f14ca6c, held to its vectors.
//! The process environment as the host gives it: the crate reads no variable itself.

use indexmap::IndexMap;

/// Environment variables, read through the host; both methods answer at once, as the
/// TypeScript's do.
pub trait Environment: Send + Sync {
    /// The variable's value, or `None` when it is not set.
    fn get(&self, name: &str) -> Option<String>;
    /// Every variable, in the host's order.
    fn snapshot(&self) -> IndexMap<String, String>;
}

/// A borrowed host's environment is its environment, so a scope can hold `&dyn Environment`.
impl<T: Environment + ?Sized> Environment for &T {
    fn get(&self, name: &str) -> Option<String> {
        (**self).get(name)
    }
    fn snapshot(&self) -> IndexMap<String, String> {
        (**self).snapshot()
    }
}
