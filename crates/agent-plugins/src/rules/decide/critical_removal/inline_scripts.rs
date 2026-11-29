//! Part of the port of `src/rules/decide/critical-removal.ts`: the scripts a command runs inline.

use std::sync::LazyLock;

use regex::Regex;

use super::{EXECUTORS, SHELLS};
use crate::rules::bash::words::ShellWord;

/// An inline shell script, as the inner shell receives it, and whether arguments after it bind
/// `$1`.
pub(super) struct InlineScript {
    pub(super) script: String,
    pub(super) bound: bool,
}

/// `/^(["'])([\s\S]*)\1$/`: the quote and the text inside it.
pub(super) fn quoted(text: &str) -> Option<(char, &str)> {
    let quote = text
        .chars()
        .next()
        .filter(|first| matches!(first, '"' | '\''))?;
    let inner = text.get(1..)?.strip_suffix(quote)?;
    Some((quote, inner))
}

pub(super) static DOUBLE_QUOTED_EXPANSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"\\([\\"$`])|\$(?:\{[0-9@*]+\}|[0-9@*])"#).ok());

/// "When the script is double-quoted, the invoking shell expands its variables before the inner
/// shell receives the script": a positional parameter of the invoking shell is empty, and `\"` is a
/// quote.
pub(super) fn expand_double_quoted(text: &str) -> String {
    DOUBLE_QUOTED_EXPANSION.as_ref().map_or_else(
        || text.to_owned(),
        |pattern| {
            pattern
                .replace_all(text, |found: &regex::Captures<'_>| {
                    found
                        .get(1)
                        .map_or_else(String::new, |escaped| escaped.as_str().to_owned())
                })
                .into_owned()
        },
    )
}

/// The script a `sh -c '...'` runs, as the inner shell sees it, or `None`.
pub(super) fn inline_script(words: &[ShellWord]) -> Option<InlineScript> {
    let at = words.iter().position(|word| word.value == "-c")?;
    let word = words.get(at + 1)?;
    let script = match quoted(&word.text) {
        Some(('"', inner)) => expand_double_quoted(inner),
        _ => word.value.clone(),
    };
    Some(InlineScript {
        script,
        bound: words.len() > at + 2,
    })
}

/// The shells a subcommand runs with `-c`: as its program, or after `-exec` and the like.
pub(super) fn inline_scripts(words: &[ShellWord]) -> Vec<InlineScript> {
    words
        .iter()
        .enumerate()
        .filter_map(|(index, word)| {
            let after_executor = index
                .checked_sub(1)
                .and_then(|before| words.get(before))
                .is_some_and(|before| EXECUTORS.contains(&before.value.as_str()));
            let runs = SHELLS.contains(&word.value.as_str()) && (index == 0 || after_executor);
            if runs {
                inline_script(words.get(index + 1..).unwrap_or_default())
            } else {
                None
            }
        })
        .collect()
}
