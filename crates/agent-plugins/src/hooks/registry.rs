//! Ported from `src/hooks/registry.ts` at sha256:d3563399655c, held to its vectors.
//!
//! `createHookRegistry` answers an object whose `with` and `without` return a new registry, or
//! the same object when nothing changes, and whose entries are the host's own objects (a handler
//! may hold the host's callback). The crate never reads a `HookRegistry`: a session's registry
//! is the crate's (`host/session_core.rs`), and an engine of its own is handed its entries
//! as `{serials, fresh}`, numbered by the host (`hooks/engine.rs`). So nothing here.
