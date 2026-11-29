//! Ported from `src/foundation/freeze.ts` at sha256:d2ede3d15e36, held to its vectors.
//! The core has nothing to freeze: a value it holds is owned, and a value it shares is behind an
//! `Arc`, which no reader can change.
