//! The hook verdict readers (`src/hooks/verdict/` in the npm package).

pub mod background;
pub mod blocked_prompt;
pub mod debug_lines;
pub mod exit2;
pub mod exit_codes;
pub mod exited;
pub mod http_response;
pub mod interpret;
pub mod mcp_answer;
pub mod model_switch;
pub mod model_verdict;
pub mod notices;
pub mod on_failure;
pub mod plain_stdout;
pub mod route;
pub mod stdout_kind;
pub mod stop_block_cap;
pub mod suspect_capture;
pub mod types;
