//! Claude Code plugin support for any agent written in Rust: the Rust implementation of
//! [Agent Plugins Extended](https://github.com/localixai/agent-plugins-extended), the same
//! specification the npm package `@localix-ai/agent-plugins` beside it implements, at the same
//! pinned revision (`spec/SOURCE.json`).
//!
//! The crate reads, validates and decides; it does no I/O. Its modules are the npm package's,
//! layer for layer (docs/ARCHITECTURE.md), so one behaviour has one home in both: a function here
//! answers what its namesake there answers, which the recorded vectors hold it to (docs/RUST.md).
//!
//! # What a host implements
//!
//! Every effect is a port, a trait in [`ports`] the host implements for the effects it uses:
//! [`PluginFiles`](ports::files::PluginFiles) and
//! [`TextFileReader`](ports::files::TextFileReader) for files,
//! [`FolderScan`](ports::folder_scan::FolderScan) for the folders a session scans,
//! [`CommandRunner`](ports::command_runner::CommandRunner) for hooks and helpers,
//! [`HttpClient`](ports::http_client::HttpClient),
//! [`McpCaller`](ports::mcp_caller::McpCaller),
//! [`ModelRunner`](ports::model_runner::ModelRunner),
//! [`Environment`](ports::environment::Environment),
//! [`Locations`](ports::locations::Locations), [`Clock`](ports::clock::Clock),
//! [`ScratchFiles`](ports::scratch_files::ScratchFiles), and the marketplace's
//! [`Sha256`](ports::marketplace::Sha256), [`ArchiveReader`](ports::marketplace::ArchiveReader),
//! [`GitTags`](ports::marketplace::GitTags) and
//! [`PluginStateStore`](ports::marketplace::PluginStateStore). A method that does I/O returns a
//! [`BoxFuture`](ports::BoxFuture) that names no runtime; a [`Signal`](ports::Signal) cancels.
//!
//! # What a host calls
//!
//! The modules' functions, with its ports: [`loading::load_plugin`] reads a plugin folder into a
//! typed plugin, [`format`](mod@format) reads and validates each plugin file,
//! [`hooks::dispatch`] runs the hooks of an event, [`rules`] decides a tool call against the
//! permission rules, [`settings`] combines the settings layers and decides each area of them,
//! [`skills`] and [`agents`] invoke skills and subagents, [`marketplace`], [`updates`] and
//! [`cli`] plan installs, updates and the `claude plugin` commands, [`convert`] moves a plugin
//! between the two plugin forms, and [`host`] holds a whole session. A host on an async runtime
//! runs the crate's futures on it; a host whose ports answer at once takes each answer with
//! [`ports::now`].
//!
//! # Example
//!
//! `examples/load_plugin.rs` is the smallest host: a plugin folder held in memory behind
//! [`PluginFiles`](ports::files::PluginFiles), loaded by [`loading::load_plugin`] with no runtime
//! (`cargo run -p agent-plugins --example load_plugin`).
//!
//! # Features
//!
//! - `conformance`: the modules' functions by name (`registry`), which the differential tests
//!   replay the recorded vectors through. A host never needs it.

pub mod agents;
pub mod cli;
pub mod convert;
pub mod format;
pub mod foundation;
pub mod hooks;
pub mod host;
pub mod ignore;
pub mod js;
pub mod loading;
pub mod marketplace;
pub mod ports;
pub mod protocol;
#[cfg(feature = "conformance")]
pub mod registry;
/// Without the `conformance` feature the modules' exports by name are left out of the build.
#[cfg(not(feature = "conformance"))]
mod registry {
    /// Expands to nothing: the exports are the `conformance` feature's.
    macro_rules! exports {
        ($($tokens:tt)*) => {};
    }
    pub(crate) use exports;
}
pub mod rules;
pub mod semver;
pub mod settings;
pub mod skills;
pub mod updates;
mod yaml;
pub mod zod;
