//! Ported from `src/host/session-content.ts` at sha256:b73bb53e4fd0, held to its vectors.
//! Here, what the core reads of it: the commands a synced skill's short name yields to
//! (`takenCommands`), which the folder skills resolve against (`session_folders`).

use crate::ports::locations::Locations;

use super::session_skill_entries::entries_of;
use super::state::HostState;

/// The commands a synced skill's short name yields to: the host's own (`SessionOptions.takenCommands`),
/// the plugins' and the host skills' (removed by `disableBundledSkills` or not: "including one that's
/// unavailable in your session", skills.md). The TypeScript kept the same array while the state and
/// the host's list were the same objects; the core compares what it answers by value instead
/// (`session_folders`).
pub fn taken_commands(
    state: &HostState,
    locations: &dyn Locations,
    own: &[String],
    host: &[String],
) -> Vec<String> {
    let plugins = entries_of(state, locations);
    own.iter()
        .cloned()
        .chain(plugins.into_iter().flat_map(|entry| entry.names))
        .chain(host.iter().cloned())
        .collect()
}
