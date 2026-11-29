# Changelog

The Rust crate `agent-plugins` (`crates/agent-plugins`), taken by git tag `rust-v<version>`. The
npm package's changes are in the root `CHANGELOG.md`; the two are versioned apart.

## Unreleased

## 0.1.0

- The first version: Agent Plugins Extended at the pinned revision (`spec/SOURCE.json`) for Rust
  hosts. It loads and validates plugins and core Agent Plugins packages (manifests, skills,
  commands, agents, hooks, MCP and LSP servers, monitors, output styles, themes, workflows),
  runs hooks and reads their output, decides tool calls against permission rules, combines the
  settings layers and decides each area of them, plans marketplace installs, updates and removals
  and the `claude plugin` commands, converts plugins between the two plugin forms, and holds a
  whole session's components. It does no I/O: every effect is a port, a trait in
  `agent_plugins::ports` the host implements. `examples/load_plugin.rs` is the smallest host.
- Its answers are held to the npm package's by the calls the package's tests record
  (`crates/agent-plugins/tests/vectors/`), replayed with the `conformance` feature, and to
  JavaScript's built-ins and the npm packages it stands in for (`semver`, `ignore`, zod's checks)
  by `crates/agent-plugins/tests/vectors/js/`.
