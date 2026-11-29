//! The differential tests: where the crate keeps what JavaScript or an npm package answers (the
//! built-ins, `semver`, `ignore`, zod), it answers each case the oracles of
//! `scripts/rust/js-oracle.ts` recorded from them in `tests/vectors/js/`.

#![expect(
    clippy::expect_used,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "test support: it reads the vectors, JSON text the oracles wrote, from disk with \
              serde_json and says a line that is no JSON is a bug"
)]

mod support;

mod coverage;
mod ignore;
mod js;
mod js_regexp;
mod registry;
mod semver;
