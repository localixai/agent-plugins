//! Ported from `src/settings/mcp/command-match.ts` at sha256:e6011b782ce4, held to its vectors.
//!
//! A `serverCommand` entry against a server (managed-mcp.md, "How `serverCommand` entries match"):
//! "Every argument, in order", so `["npx", "-y", "server"]` matches neither `["npx", "server"]` nor
//! `["npx", "-y", "server", "--flag"]`. The `env` block is not compared: the caller passes the command
//! and arguments only. Both sides are `${VAR}`-expanded before they are compared ("Environment
//! variables in `serverCommand` and `serverUrl` entries"); `expandEntry` is the entry side, and the
//! server's command arrives expanded from the live environment.

/// The entry-side `${VAR}` expansion.
pub trait ExpandEntry: Send + Sync {
    /// The text with its references expanded.
    fn expand(&self, text: &str) -> String;
}

impl<F: Fn(&str) -> String + Send + Sync> ExpandEntry for F {
    fn expand(&self, text: &str) -> String {
        self(text)
    }
}

/// Whether the entry's arguments, each expanded, are the server's command and arguments.
#[must_use]
pub fn command_matches(
    entry: &[String],
    server: &[String],
    expand_entry: &dyn ExpandEntry,
) -> bool {
    let wanted: Vec<String> = entry.iter().map(|part| expand_entry.expand(part)).collect();
    wanted.len() == server.len() && wanted.iter().zip(server).all(|(part, other)| part == other)
}
