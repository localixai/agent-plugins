//! [`MODULES`]: every module with exports, one file per layer of `src/` in module path order,
//! joined into one table when the crate is compiled. A module ported adds its `EXPORTS` to its
//! layer's file.

use super::{Answer, Module};
use crate::js::JsValue;

mod agents;
mod cli;
mod convert;
mod format;
mod foundation;
mod hooks;
mod host;
mod loading;
mod marketplace;
mod protocol;
mod rules;
mod settings;
mod skills;
mod updates;

/// The layers' tables, in module path order.
const LAYERS: &[&[Module]] = &[
    agents::AGENTS,
    cli::CLI,
    convert::CONVERT,
    format::FORMAT,
    foundation::FOUNDATION,
    hooks::HOOKS,
    host::HOST,
    loading::LOADING,
    marketplace::MARKETPLACE,
    protocol::PROTOCOL,
    rules::RULES,
    settings::SETTINGS,
    skills::SKILLS,
    updates::UPDATES,
];

/// How many modules [`LAYERS`] holds.
const COUNT: usize = count(LAYERS);

/// Every module with exports.
pub const MODULES: &[Module] = &flatten::<COUNT>(LAYERS);

const fn count(layers: &[&[Module]]) -> usize {
    let mut total = 0;
    let mut at = 0;
    while at < layers.len() {
        total += layers[at].len();
        at += 1;
    }
    total
}

const fn no_call(_: &str, _: &[JsValue]) -> Option<Answer> {
    None
}

/// The layers' tables as one; an index out of bounds fails the build, never the run.
const fn flatten<const N: usize>(layers: &[&[Module]]) -> [Module; N] {
    let mut out = [Module {
        name: "",
        functions: &[],
        call: no_call,
    }; N];
    let mut filled = 0;
    let mut layer = 0;
    while layer < layers.len() {
        let mut at = 0;
        while at < layers[layer].len() {
            out[filled] = layers[layer][at];
            filled += 1;
            at += 1;
        }
        layer += 1;
    }
    out
}
