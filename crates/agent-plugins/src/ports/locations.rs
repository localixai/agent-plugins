//! Ported from `src/ports/locations.ts` at sha256:7be87b6b6e61, held to its vectors.
//! The host's own paths: the home and project folders, where a plugin is and keeps its data, and
//! how two path parts join on its system.

use super::{BoxFuture, Signal};

/// Where things are on the host. The methods the TypeScript answers at once answer at once here
/// too; `plugin_data` and `existing_directory` wait, as the TypeScript's promises do.
pub trait Locations: Send + Sync {
    /// The user's home folder.
    fn home_dir(&self) -> String;
    /// The project folder the session runs in.
    fn project_dir(&self) -> String;
    /// The folder a plugin is loaded from.
    fn plugin_root(&self, plugin_id: &str) -> String;
    /// The plugin's data folder (`${CLAUDE_PLUGIN_DATA}`), created when first asked for.
    fn plugin_data<'a>(
        &'a self,
        plugin_id: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, String>;
    /// `relative_path` joined to `base` as the host's system joins paths.
    fn join_path(&self, base: &str, relative_path: &str) -> String;
    /// The first of `candidates` that is an existing directory.
    fn existing_directory<'a>(
        &'a self,
        candidates: &'a [String],
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<String>>;
}

/// A borrowed host's locations are its locations, so a scope can hold `&dyn Locations`.
impl<T: Locations + ?Sized> Locations for &T {
    fn home_dir(&self) -> String {
        (**self).home_dir()
    }
    fn project_dir(&self) -> String {
        (**self).project_dir()
    }
    fn plugin_root(&self, plugin_id: &str) -> String {
        (**self).plugin_root(plugin_id)
    }
    fn plugin_data<'a>(
        &'a self,
        plugin_id: &'a str,
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, String> {
        (**self).plugin_data(plugin_id, signal)
    }
    fn join_path(&self, base: &str, relative_path: &str) -> String {
        (**self).join_path(base, relative_path)
    }
    fn existing_directory<'a>(
        &'a self,
        candidates: &'a [String],
        signal: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<String>> {
        (**self).existing_directory(candidates, signal)
    }
}
