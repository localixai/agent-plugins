//! The hook engine (`src/hooks/` in the npm package): what a hook's JSON output and exit
//! code mean, and what its input carries. Only the folders already in the crate are declared.

pub mod assemble;
pub mod contracts;
pub mod core;
pub mod dispatch;
pub mod engine;
pub mod env_file;
pub mod handlers;
pub mod input;
pub mod interrupt;
pub mod output;
pub mod register;
pub mod registry;
pub mod run_all;
pub mod run_facts;
pub mod select;
pub mod source_kind;
pub mod verdict;
