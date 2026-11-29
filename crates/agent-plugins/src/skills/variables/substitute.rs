//! Part of the port of `src/skills/variables.ts`: substituting the variables in a skill's text.

use super::SkillVariables;
use crate::format::issues::PluginIssue;
use crate::js::promise_all;
use crate::js::regexp::RegExp;
use crate::loading::resolve::substitute::{FieldPolicy, Substituted, TokenReference};
use crate::loading::resolve::substituter::{Substituter, substituter};
use crate::loading::resolve::surfaces::{SubstitutionSurface, surface_policy_of};
use crate::ports::BoxFuture;
use crate::ports::environment::Environment;
use crate::ports::locations::Locations;
use crate::rules::memo::{LIMIT, Memo, memoize};
use serde::Serialize;
use std::sync::LazyLock;

/// What `substituteVariables` gives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VariablesSubstituted {
    /// The text.
    pub text: String,
    /// Warnings from the shared substitution, for a plugin skill only.
    pub issues: Vec<PluginIssue>,
}

/// A reference to one of the names, with the optional `:-default` the shared grammar reads; built once per name list.
pub(super) static REFERENCE_PATTERN: LazyLock<Memo<Option<RegExp>>> = LazyLock::new(|| {
    memoize(
        |alternation| {
            RegExp::new(
                &format!("(\\$\\{{(?:{alternation})(?::-[^{{}}]*)?\\}})"),
                "",
            )
            .ok()
        },
        LIMIT,
    )
});

pub(super) fn reference_to(names: &[String]) -> Option<RegExp> {
    REFERENCE_PATTERN.get(&names.join("|"))
}

/// One pass: the text and issues, what was referenced, and the substituter whose `variable` the
/// shell's environment reads.
pub struct Pass<'a, L, E> {
    /// The text.
    pub text: String,
    /// Warnings, for a plugin skill only.
    pub issues: Vec<PluginIssue>,
    /// What the pieces referenced.
    pub referenced: Vec<TokenReference>,
    /// The substituter of the pass (`variable` is its method).
    pub variable: Substituter<'a, L, E>,
}

/// `${CLAUDE_*}` in `text` under one policy, in one pass (a value is never scanned again). A
/// reference this skill leaves as written splits the text: the pieces between are substituted, the
/// reference is kept.
pub async fn substitute_pass<'a, L: Locations + Clone + 'a, E: Environment>(
    text: &str,
    vars: &'a SkillVariables<L, E>,
    policy: &FieldPolicy,
    path: &str,
) -> Pass<'a, L, E> {
    let pieces: Vec<String> = match reference_to(&vars.literal) {
        Some(pattern) if !vars.literal.is_empty() => pattern
            .split(text)
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect(),
        _ => vec![text.to_owned()],
    };
    let run = substituter(&vars.scope);
    let done = promise_all(
        pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| -> BoxFuture<'_, Substituted> {
                // The odd pieces are the references the split kept.
                if index % 2 == 1 {
                    Box::pin(std::future::ready(Substituted {
                        text: piece.clone(),
                        issues: vec![],
                        referenced: vec![],
                        unresolved: Default::default(),
                    }))
                } else {
                    Box::pin(run.run(piece, policy, path))
                }
            })
            .collect(),
    )
    .await;
    Pass {
        text: done.iter().map(|piece| piece.text.as_str()).collect(),
        issues: if vars.reports_issues {
            done.iter().flat_map(|piece| piece.issues.clone()).collect()
        } else {
            vec![]
        },
        referenced: done
            .into_iter()
            .flat_map(|piece| piece.referenced)
            .collect(),
        variable: run,
    }
}

/// `${CLAUDE_*}` in skill content: the paths written in. Used for the skill's Markdown, the text a
/// `!` command's permission check reads, and the Bash rules of `allowed-tools`
/// (`substituteAllowedTools`).
pub async fn substitute_variables<L: Locations + Clone, E: Environment>(
    text: &str,
    vars: &SkillVariables<L, E>,
    path: &str,
) -> VariablesSubstituted {
    let policy = surface_policy_of(SubstitutionSurface::MarkdownContent);
    let Pass { text, issues, .. } = substitute_pass(text, vars, &policy, path).await;
    VariablesSubstituted { text, issues }
}
