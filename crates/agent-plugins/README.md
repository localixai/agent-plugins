# agent-plugins (Rust)

Claude Code plugin support for any agent written in Rust: an implementation of
[Agent Plugins Extended](https://github.com/localixai/agent-plugins-extended). The npm package
`@localix-ai/agent-plugins` in the same repository implements the same spec in TypeScript for
JavaScript hosts; the two are independent and are held to one behaviour by the calls the
package's tests record, which this crate replays (docs/RUST.md in the repository).

The crate reads, validates and decides; it does no I/O. Files, commands, requests, the
environment and the clock are ports: traits in `agent_plugins::ports` that the host implements.
A method that does I/O returns a future that names no runtime, so a host on any async runtime
runs the crate's futures on it, and a host whose ports answer at once takes each answer with
`ports::now`. The crate's top-level documentation lists the ports and the modules a host calls;
[`examples/load_plugin.rs`](examples/load_plugin.rs) loads a plugin from a folder held in memory:

```sh
cargo run -p agent-plugins --example load_plugin
```

The `conformance` feature adds the modules' functions by name, which the crate's differential
tests replay the package's recorded calls through. A host does not need it.

A Rust host takes the crate by its git tag; it is not on crates.io:

```toml
[dependencies]
agent-plugins = { git = "https://github.com/localixai/agent-plugins", tag = "rust-v0.1.0" }
```

No release is tagged yet. What each version changed is in [CHANGELOG.md](CHANGELOG.md).

MIT licensed.
