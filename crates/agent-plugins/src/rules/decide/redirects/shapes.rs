//! The shapes of `src/rules/decide/redirects.ts`: `RedirectFacts`, `NO_REDIRECTS` and `Target`
//! with its kind and source, which the judging in the parent module reads and writes.

use crate::rules::bash::words::ShellWord;

/// Redirections (permissions.md, "Redirections"): "Claude Code checks the redirect target against
/// your file rules as if Claude wrote or read that file directly". An output target (`>`, `>>`,
/// `2>`, and the files a `tee` writes) goes through the `Edit` rules, protected paths and the
/// working directories; an input target (`<`) through the `Read` rules and the working
/// directories. "Targets with no file behind them aren't checked: `/dev/null`, file-descriptor
/// forms such as `2>&1` and `<&3`, and here-docs and here-strings." Judgment (spec/judgments.md): a
/// relative target after a `cd` in the same command, output or input, cannot be told from the
/// text, so it needs approval; so does a target a variable or substitution hides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the package's shape: one fact per flag"
)]
pub struct RedirectFacts {
    /// A target is denied by an `Edit` rule (output) or a `Read` rule (input): "deny rules block
    /// in every mode".
    pub denied: bool,
    /// A target needs approval, whatever allow rule covers the command.
    pub approval: bool,
    /// An output target is a protected path.
    pub protected_write: bool,
    /// A redirect writes a file that only the working directories cover, no `Edit` allow rule: "as
    /// if Claude wrote ... that file directly", which only a mode that accepts such an edit lets
    /// through.
    pub in_scope_write: bool,
}

/// `NO_REDIRECTS`.
pub const NO_REDIRECTS: RedirectFacts = RedirectFacts {
    denied: false,
    approval: false,
    protected_write: false,
    in_scope_write: false,
};

/// Where a target comes from, which sets how it is judged:
/// - `redirect`: a redirection; a glob or an unsure text needs approval, a write in scope is an
///   edit;
/// - `tee`: a file `tee` writes, judged as a redirect but `Bash(tee *)` covers one in scope;
/// - `operand`: a file a recognized file command names (`file_targets.rs`): a Bash rule covers one
///   in scope; a glob is judged by its directory, a `..` after a directory segment needs approval;
/// - `unchecked`: a file a command names that Claude Code does not path-check (`less`, `chmod`):
///   only a `Read` or `Edit` deny or ask rule applies (docs/SECURITY.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetSource {
    /// `redirect`.
    Redirect,
    /// `tee`.
    Tee,
    /// `operand`.
    Operand,
    /// `unchecked`.
    Unchecked,
}

/// `Target['kind']`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    /// `output`.
    Output,
    /// `input`.
    Input,
}

/// A file a command names or redirects to.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    /// `word`.
    pub word: ShellWord,
    /// `kind`.
    pub kind: TargetKind,
    /// A `cd` ran earlier in the command (an operand is read against the starting directory).
    pub after_cd: bool,
    /// `source`.
    pub source: TargetSource,
}

impl Target {
    /// A target of `word`.
    #[must_use]
    pub fn new(word: &ShellWord, kind: TargetKind, after_cd: bool, source: TargetSource) -> Self {
        Self {
            word: word.clone(),
            kind,
            after_cd,
            source,
        }
    }
}
