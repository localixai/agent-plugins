# The Rust crate

`crates/agent-plugins` is the second implementation of Agent Plugins Extended in this
repository, for Rust hosts (llx). The npm package (`src/`) is the first: pure TypeScript, for
JavaScript hosts. The two are independent, implement the same spec at the same pinned revision
(`spec/SOURCE.json`), and are held to one behaviour by one set of recorded vectors: the package
records what its functions answer, and the crate replays every recorded call. A Rust host takes
the crate by git tag (`rust-v<version>`, `crates/agent-plugins/README.md`); it has its own
version and `crates/agent-plugins/CHANGELOG.md`, apart from the package's.

The crate reads, validates and decides; it does no I/O. Every effect (a file read, a command, a
request, the clock) is a port, a trait in `agent_plugins::ports` the host implements; a method
that does I/O returns a future that names no runtime. `crates/agent-plugins/src/lib.rs` lists
what a host implements and calls, and `crates/agent-plugins/examples/load_plugin.rs` is the
smallest host. Its modules are the package's, layer for layer
(docs/ARCHITECTURE.md), so one behaviour has one home in each implementation.

## Ports and their sources

A Rust module that implements a module of `src/` names it in its first line, with the hash of
the TypeScript text it answers as:

```rust
//! Ported from `src/format/issues.ts` at sha256:0123456789ab, held to its vectors.
```

`bun scripts/rust/ports.ts --check` fails on a port whose source is gone or whose source changed
since its hash, so a TypeScript change the crate has not followed fails the crate's check (E7).
`ports.ts --diff <rs>` shows the TypeScript diff since the hash: what the port has to take.
`ports.ts --stamp <rs>` writes the current hash, and is run only after that module's vectors are
recorded again from the new text and the crate replays them green: a stamp means "verified".

## Conformance: one spec, two suites

The package's tests (`tests/<module>/`, each behaviour under `spec(id)`) are the spec's
executable form. The crate is held to them through what they call:

1. **Recorded vectors.** `bun scripts/rust/record.ts [tests/<path>…]` runs the package's tests
   with a recorder preloaded (`scripts/rust/recorder/`): `src/` is loaded with every exported
   function wrapped (`transform.ts`), and each call whose arguments are plain data is written
   with what it returned or threw and the requirement ids the calling test ran under, into
   `crates/agent-plugins/tests/vectors/<module>.jsonl`. `crates/agent-plugins/tests/vectors/SOURCES.json` keeps the
   spec revision and the hash of each module the vectors were recorded from. With no paths it
   runs every test file (a heavy run); with paths it adds what those files record. The vectors
   are a cache of the package's tests, not a source: `crates/agent-plugins/tests/vectors/` is
   ignored by git except `crates/agent-plugins/tests/vectors/js/`, and `crates/agent-plugins/scripts/check` (so CI, `.github/workflows/rust.yml`,
   after `bun install`) records every vector before it replays them, so the replay always holds
   the crate to the TypeScript as it is (`AGENT_PLUGINS_KEEP_VECTORS=1` replays the ones on disk).
2. **Replay.** `cargo test --features conformance --test differential`
   (`crates/agent-plugins/tests/differential/registry.rs`) calls each export by its TypeScript
   name with the recorded arguments and compares its answer with the recorded one. `JsValue` is the crate's value for what the package types `unknown` or reads
   from JSON; the vectors spell what JSON lacks as `{"$undefined": true}` and
   `{"$number": "NaN" | "Infinity" | "-Infinity" | "-0"}`. An object member set to `undefined`
   compares as an absent one on both sides, as `toEqual` compares them. An async export that
   settles without waiting on a port is declared `awaited` and polled once; one that waits on a
   port answers a fault, never a result.

   **The replay is exact about what it covers** (`crates/agent-plugins/tests/differential/coverage.rs`).
   Every export the vectors record (a vector file's module and each line's `fn`) is replayed by
   the registry or named in `crates/agent-plugins/tests/differential/not_replayed.txt` with the
   reason: one line `<module>#<fn> — <why>`, or `<folder>/** — <why>` for a folder of `src/` the
   crate does not port (`mods/`, `testing/`). The check fails, naming them sorted, on a recorded
   export neither replayed nor listed, and on a line that names something the registry replays
   now or the vectors no longer record; so a port that forgets an export in its `exports!` block
   fails, and the list never keeps a stale line. When a port gains an export, its line goes; when
   a test starts recording a function the crate cannot be called with (a native port, a closure,
   a class instance), its line comes with the reason. A function that mutates its argument and
   answers nothing (`rules/bash/scanner#readList`, `#skipUnit`) is listed: the vectors record
   arguments before the call only, and its effects are replayed through the functions that call
   it (`scanCommand`, `splitCommand`).

   The other direction is a report, not a failure: "exported, never recorded" prints how many
   registry exports no test records (412 at the last full recording) and names those that are
   functions (21), so a test can be written for each. The rest (391) are constants a TypeScript
   test never reads directly: a constant export is checked by the crate's unit tests or not at
   all.
3. **JavaScript itself.** Where an answer rests on a built-in (`JSON.parse`'s error text,
   `Number(text)`, `new URL`, `normalize`, `RegExp`) or an npm package the crate replaces
   (`semver`, `ignore`, zod's checks), `bun scripts/rust/js-oracle.ts` records Bun's answers on
   fixed seeds into `crates/agent-plugins/tests/vectors/js/`, and the differential tests hold the crate to each case.
4. **The oracle and the corpus.** `spec/oracle/` (what Claude Code did with fixture plugins) and
   the spec's corpus verdicts are read by both suites.

### Call by name: the `conformance` feature

Replaying a vector needs each export callable by name with the recorded arguments. Each module
declares its sync exports in an `exports!` block at its end, and `crate::registry` joins them
into one table (`MODULES`, `answer`). The table is built only with the `conformance` cargo
feature, which the differential test target requires (`required-features`); without it
`exports!` expands to nothing, so a host's build carries no call by name. A host calls the
modules' Rust functions and implements the port traits.

### Async exports: replay with the port dialogue

An export that takes a port or is `async` in the TypeScript gets the same proof through its
dialogue with the host. The recorder wraps each port object a test passes in (the arguments
that are objects with methods, by `src/ports/` interface) so every method call is logged with
its arguments and the answer the test's port gave, in order, beside the call:

```json
{"fn":"readTextOf","args":[{"$port":"files"},"/p/a.md",{"$undefined":true}],
 "dialogue":[{"port":"files","method":"readText","args":["/p/a.md",{"$undefined":true}],
              "answer":{"result":"# A"}}],
 "outcomes":[{"result":{"text":"# A"}}]}
```

The crate's test (to be built: a `scripted` module of the differential tests) builds a scripted
port per `$port`: a plain
implementation of the port trait that answers each method from the dialogue and fails the case
on a call the dialogue does not hold, then runs the export to completion on a minimal executor
and compares the outcome. The port traits are the host's ordinary ones, so the scripted port is
exactly what a Rust host writes; the order of calls the port sees is part of what is compared,
as with recorded traces. A callback argument is scripted the same way, as a port with one method
`call`.

## Failures and cancellation

A port's failure is its return type, as `src/ports/failure.ts` has it for the package: a method
that can fail returns `Result<T, PortFailure>`, an absent file is `None`, a path that could not be
checked is a `FileStat` with `check_failed`. A Rust port has no throw, so where the TypeScript
catches a port that rejects and words what it caught, the port's method returns the failure and the
crate words the same answer:

- `TextFileReader::read_text` answers `Result<Option<String>, PortFailure>`: a scope scan skips a
  refused file with `cannot be read: <message>; skipped` (`foundation/folder_read.rs`), and a
  skill's body reader (`ReadBody::read_body`, the same `Result`) that fails is
  `The skill file cannot be read: <message>` (`host/session_skill_expand.rs`).
- `CommandRunner::run` answers `Result<CommandResult, PortFailure>`: a hook whose runner fails is
  `not-started` with `Hook could not run: <message>` (`hooks/run_all/one.rs`); a background run's
  delivery is `Result<BackgroundDelivery, PortFailure>`, and one that fails ends the `once` hold as
  failed (`hooks/run_all.rs`) and delivers nothing (`hooks/output/background.rs`).
- `ScratchFiles::write` answers `Result<String, PortFailure>`, and a write that did not happen
  cuts the text with the port's message, as the package's rejected write does.

Where the package does not catch, a rejection rejects its whole call, and the crate returns the
`PortFailure` up through every caller: a skill, agent, command, output style, theme or workflow
file a plugin's load cannot read fails the load (`loading/readers_text.rs`,
`loading/readers_assets.rs`, a core package's `SKILL.md` in `loading/core/skills.rs`), a file the
validator cannot read fails the validation (`loading/validate/components.rs`), and a core
handler's runner that fails rejects the dispatch (`hooks/core/run.rs`,
`host/session_core_dispatch.rs`).

### Cancellation

A `Signal` (`agent_plugins::ports::Signal`) is the package's `AbortSignal`: a flag the host sets
with `abort()` and every clone sees. The crate hands it to each port call and reads it where the
TypeScript reads `signal.aborted` as a value (`if (signal.aborted) return CANCELLED`). Where the
TypeScript calls `signal.throwIfAborted()` to reject the whole call, a Rust host drops the crate's
future instead: that is how a Rust future is cancelled, and the ports, handed the same signal,
stop their own I/O.

## Rules

| Id  | Rule |
| --- | --- |
| RS1 | A module of `src/` is a module of the crate, file for file: `crates/agent-plugins/src/format/code_points.rs` is `crates/agent-plugins/src/format/code_points.rs`, and a folder such as `src/format/` is `crates/agent-plugins/src/format.rs` beside its folder. Layers are the package's (docs/ARCHITECTURE.md): a module uses only its own folder and lower layers. |
| RS2 | An exported function keeps its name in snake case and answers what its namesake answers. Its recorded calls (`tests/vectors/<module>.jsonl`) hold its answers. |
| RS3 | No I/O, no ambient state: files, commands, requests, the environment and the clock are ports (`crates/agent-plugins/src/ports/`), traits whose methods that do I/O return a `BoxFuture`. A function is `async` only where it awaits a port. The crate never spawns, sleeps or blocks (clippy.toml's disallowed list). |
| RS4 | No panic: no `unwrap`, `expect`, `panic!`, indexing that can fail, or slicing inside a character. A plugin's mistake is a `PluginIssue`, as in the package. |
| RS5 | The lints in `Cargo.toml` are hard. An exception is an `#[expect(lint, reason = "...")]` on the smallest item. At most 300 lines of working code per file (blank lines, comments and an inline `#[cfg(test)]` module not counted; `check:size`, S1) and 100 per function; a longer file moves its tests to `<file>/tests.rs` and splits by responsibility into submodules beside it, each naming in its `//!` which part of the TypeScript file it holds. `x.rs` beside `x/`, never `mod.rs`. |
| RS6 | JavaScript's semantics where they reach a result live in `crates/agent-plugins/src/js.rs`: UTF-16 length and order (`code_unit_length`, `compare_code_units`), `trim`'s blanks, a number's text. A regular expression keeps JavaScript's classes: `\d`, `\w` and `\b` are ASCII there (spell them `[0-9]`, `[A-Za-z0-9_]` or use `(?-u:...)`), `\s` is `js::is_whitespace`'s set. |
| RS7 | Shapes are the package's JSON: an interface is a struct with `#[serde(rename_all = "camelCase")]`, an optional member an `Option` that is skipped when `None`, a union of strings an enum renamed to its strings, a tagged union an enum with `#[serde(tag = "...")]`. A value the package types `unknown`, or reads from JSON or YAML, is a `js::JsValue` (`undefined`, `NaN`, the infinities and `-0` included; `JsValue::Undefined` is a missing argument); a `number` field that may hold one of those four is serialized with `js::value::serialize_number`. Member order is the package's: a `JsObject` keeps order, maps are `IndexMap`. The library reads and writes JSON itself and depends on no JSON library: `clippy.toml` disallows `serde_json::Value` and `serde_json::from_str`, which the differential tests use to read the vectors. |
| RS9 | A port mirrors its source so a TypeScript diff applies to it at a glance: the same functions in the same order, the same names, tables copied verbatim in the same order, the spec citations of the doc comments kept. Its first line is its port header (below), stamped only when its vectors, recorded again from the source, replay green. |
| RS8 | A dependency earns its place, with its reason in a comment beside it in `Cargo.toml`: `serde`, `indexmap`, `regex`, `regress` (ECMAScript's own regular expressions, lookaround and backreferences, on UTF-16, for a pattern from input: a hook's matcher, a relevance signal), `url` (the WHATWG URL parser, so no URL parser of our own is kept current) and `unicode-normalization` (`String.prototype.normalize`'s four forms, so no Unicode table of our own is kept current) so far; `serde_json` only in the tests. An MCP tool's input schema is checked by the package's own table of the draft 2020-12 keywords (`format/mcp_schema_check.rs`), ported as it is, so the crate words each problem as the package does. The npm package's `yaml` is ported by hand instead (`crates/agent-plugins/src/yaml.rs`): no YAML crate words and places its errors as the package does, keeps the comments an edit must keep, or writes what its `stringify` writes. |

## Where the crate answers differently

Only where Rust cannot hold what JavaScript holds, each a decision written here and in the
module's doc comment, never a silent difference:

- **JSON nested past 1000 levels is refused** (`JSON Parse error: Nesting deeper than 1000
  levels`), where JavaScriptCore reads any depth: a `JsValue` that deep overflows the
  stack when it is dropped or printed, which would end the host's process. No plugin file comes
  near it.
- **A lone surrogate** (`"\ud800"`) reads as U+FFFD: a Rust string holds only whole characters.
  The oracles leave such cases out.
- **A lookup by a name from input reads own keys only.** Where the TypeScript indexes a table
  with a name it was given (`VARIANTS[transport][field]` in `format/core/mcp-server`,
  `ENTRY_COMMANDS[type]` in `format/mcpb-manifest`, a saved setting by its key), a name like
  `constructor`, `toString` or `__proto__` reached `Object.prototype` and answered a function;
  the crate answers "not there", which is what the tables mean.
- **YAML nested past 128 collections is refused** with the package's own error for its stack
  running out (`Maximum call stack size exceeded.`), read or written, where Bun's stack lets the
  package go past 5,000 levels. A level costs the crate about 8 KiB of stack in a debug build,
  so a host's thread with a small stack still reads it (`crates/agent-plugins/src/yaml.rs`, `MAX_DEPTH`). No
  frontmatter comes near it.
- **A workflow script nested past 128 levels** (`${...}` inside templates, arrays and objects
  inside the `meta` literal) is the package's own problem for its stack running out (`code nested
  too deep to scan (Maximum call stack size exceeded.)`, `… to read (…)`), where Bun's stack lets
  the package go thousands of levels deeper (`format/js_tokens.rs`, `format/js_literal.rs`,
  `MAX_NESTING`). No script comes near it.
- **Brace groups nested past 128 in a `paths` pattern** (`{a}{b}…` or `{a,{b,…}}`) are the
  package's own error for its stack running out (`Maximum call stack size exceeded.`), where Bun's
  stack lets the expansion go deeper (`skills/path_gate.rs`, `MAX_NESTING`). No pattern comes near it.
- **YAML beyond the crate schema**: the frontmatter reads the YAML 1.2 core schema, and so does the
  core, always. The package also knows `!!binary`, `!!set`, `!!omap`, `!!pairs` and
  `!!timestamp` (a `Uint8Array`, a `Set`, a `Map`, a `Date`), and reads a `%YAML 1.1` document
  (`%YAML 1.1` then `--- {x: yes}`) with YAML 1.1's schema (`yes` is `true`); the crate reads such
  a value as its untagged self (`"aGk="`, `{"a": null}`, `"2001-12-14"`) and `yes` as text.
- **Unicode is the crate's version, 18, where Bun's ICU (78) is Unicode 17.** `normalize` (the
  `unicode-normalization` crate) and `toUpperCase` and `toLowerCase` (Rust's own) know the
  characters Unicode 18 added, which Bun leaves as they are: 68 characters with a compatibility
  decomposition (`NFKC`, `NFKD`; U+0558, U+058B, U+058C, U+209D–U+209F, U+107BB–U+107BF,
  U+1B123–U+1B126 among them) and about 20 case pairs (U+A7DD, U+A7E2, U+AB4B, U+AB4C,
  U+1DF40–U+1DF75 among them, and the new capital of U+027C). `NFC` and `NFD` agree on every code
  point. An archive's names are folded with them (`marketplace/archive-scan`), where a new pair
  can only fold two names together and refuse more. The oracle's texts leave these characters out.
- **A background hook's process starts when the host drives its delivery.** A dispatch returns
  each background hook's delivery as a future in `DispatchOutcome::background`
  (`hooks/dispatch.rs`) and the process runs inside it, where the package's run has started the
  process before the dispatch returns. A host drives each delivery at once (spawns it on its
  runtime) to start it as the package does.
- **A YAML alias inside its own anchor** (`x: &a [*a]`) reads as `[[]]`: the package gives an
  array that holds itself, which a `JsValue` cannot hold.
- **A regular expression is JavaScriptCore's, not the spec's, where the two differ**
  (`js::regexp`): with `u` or `v` an escaped character past ASCII (`\é`) is that character, as
  Bun reads it (the spec and V8 refuse it). Five corners stay the engine's: a `v` pattern holding
  what JavaScriptCore refuses (`\q`, `\00`, a lone `]`, `{` or `}`, `\c1`, `\1` with no group)
  compiles; without `u`, `i` relates the letters Unicode 16 added to their case partners (U+019B,
  U+0264, U+1C89, U+1C8A, U+A7CB–U+A7DC), whose pattern case table in JavaScriptCore is older than
  its `toUpperCase`; a pattern without `u` whose backreference `i` applies to and which also turns
  `i` on or off for a group folds by Unicode's case folding (`ſ` meets `s`), not by
  `Canonicalize`; a lone surrogate in a capture reads as U+FFFD (above); and the reason of a
  `SyntaxError` is read from the engine's error and the pattern's text, so a pattern the oracle
  never met may name another reason than JavaScriptCore would. No module compiles with `v`, and
  none shows the reason. Neither engine bounds backtracking (`/(a+)+$/` on a text of 26 `a`s took
  JavaScriptCore 0.6 s): the crate adds no limit the spec does not state.
## When the spec moves

The spec moves first, the package follows, then the crate (AGENTS.md, E7):

1. `bun run spec:sync main`, then the package's tests: a requirement the spec added or changed
   is a test under `spec(id)` in `tests/<module>/`, failing first; then the TypeScript until
   `bun run check` passes.
2. `bun scripts/rust/ports.ts --check` names every port whose source changed; `--diff <rs>` shows
   what each has to take.
3. Record the changed modules' vectors (`bun scripts/rust/record.ts tests/<module>/…`), change
   the ports until `cargo test --features conformance --test differential` replays them green, and `--stamp` them.
4. `crates/agent-plugins/scripts/check`, then both halves are committed together.

## Commands

| Task | Command |
| --- | --- |
| Every check of the crate | `crates/agent-plugins/scripts/check` |
| The differential tests | `cargo test -p agent-plugins --features conformance --test differential` |
| The smallest host | `cargo run -p agent-plugins --example load_plugin` |
| Record vectors from some test files | `bun scripts/rust/record.ts tests/<path>…` |
| Record every vector (heavy) | `bun scripts/rust/record.ts` |
| The JavaScript oracles | `bun scripts/rust/js-oracle.ts` |
| Ports and their currency | `bun scripts/rust/ports.ts` (`--check`, `--diff <rs>`, `--stamp <rs>`) |
| Release | tag `rust-v<version>` (`.github/workflows/rust-release.yml`) |
