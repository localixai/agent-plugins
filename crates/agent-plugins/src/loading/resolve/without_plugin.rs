//! Ported from `src/loading/resolve/without-plugin.ts` at sha256:c22b82f315de, held to its vectors.
//!
//! Judgment (spec/judgments.md): a handler of no plugin (a settings file's) has no plugin folder
//! and no data folder, so the two plugin variables stay as written instead of naming the folder of
//! a plugin that is not there. The docs show these two only in plugin hooks. Every method
//! delegates to the host's `Locations`.

use crate::ports::locations::Locations;
use crate::ports::{BoxFuture, Signal};

/// `${CLAUDE_PLUGIN_ROOT}`, as written.
const PLUGIN_ROOT: &str = "${CLAUDE_PLUGIN_ROOT}";
/// `${CLAUDE_PLUGIN_DATA}`, as written.
const PLUGIN_DATA: &str = "${CLAUDE_PLUGIN_DATA}";

/// The host's `Locations` with no plugin: the two plugin folders stay their variables.
#[derive(Clone, Debug)]
pub struct WithoutPlugin<L>(L);

/// `locations` for a handler of no plugin.
pub const fn locations_without_plugin<L: Locations>(locations: L) -> WithoutPlugin<L> {
    WithoutPlugin(locations)
}

impl<L: Locations> Locations for WithoutPlugin<L> {
    fn home_dir(&self) -> String {
        self.0.home_dir()
    }

    fn project_dir(&self) -> String {
        self.0.project_dir()
    }

    fn plugin_root(&self, _: &str) -> String {
        PLUGIN_ROOT.to_owned()
    }

    fn plugin_data<'a>(&'a self, _: &'a str, _: Option<&'a Signal>) -> BoxFuture<'a, String> {
        Box::pin(std::future::ready(PLUGIN_DATA.to_owned()))
    }

    fn join_path(&self, base: &str, relative_path: &str) -> String {
        self.0.join_path(base, relative_path)
    }

    fn existing_directory<'a>(
        &'a self,
        candidates: &'a [String],
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<String>> {
        self.0.existing_directory(candidates, signal)
    }
}
