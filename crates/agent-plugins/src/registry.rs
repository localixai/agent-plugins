//! The crate's functions by name, for replaying the calls the npm package's tests recorded
//! (`tests/vectors/`, docs/RUST.md, "Vectors"). Built only with the `conformance` feature: a Rust
//! host calls the modules directly and never needs it.
//!
//! A function is named `<module>#<function>`: the module is the npm package's path under `src/`
//! without `.ts`, the function its exported name (`format/path-text#isWithin`), so a recorded call
//! and the Rust function that answers it are one name apart. [`answer`] takes the arguments as
//! [`JsValue`]s and gives an [`Answer`]: the function's result, what it throws, or a fault (an
//! unknown name, arguments that do not decode), which is never an answer of the function. A result
//! that is `None` is `undefined` unless the export says `nullable`.
//!
//! Each module declares its exports with `exports!` at the end of its file, and [`MODULES`] lists
//! those modules.

mod exports;
mod modules;
mod wire;

pub(crate) use exports::exports;
pub use modules::MODULES;
pub use wire::Answer;
#[doc(hidden)]
pub use wire::{Rest, apply, awaited, fallible, nullable, ok, run, sign};

use crate::js::JsValue;

/// One module's exports, as `exports!` declares them.
#[derive(Debug, Clone, Copy)]
pub struct Module {
    /// The npm package's module path under `src/`, without `.ts`.
    pub name: &'static str,
    /// Its exported functions, in the order the module declares them.
    pub functions: &'static [&'static str],
    /// Answers a call of one of `functions`, or `None` for a name it does not export.
    pub call: fn(&str, &[JsValue]) -> Option<Answer>,
}

/// Answers a call: `name` is `<module>#<function>`, `args` the arguments as they decoded.
#[must_use]
pub fn answer(name: &str, args: &[JsValue]) -> Answer {
    let Some((module, function)) = name.split_once('#') else {
        return Answer::Fault(format!("`{name}` names no function: <module>#<function>"));
    };
    MODULES
        .iter()
        .find(|candidate| candidate.name == module)
        .and_then(|found| (found.call)(function, args))
        .unwrap_or_else(|| Answer::Fault(format!("`{name}` is not exported")))
}
