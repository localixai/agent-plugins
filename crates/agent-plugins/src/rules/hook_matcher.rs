//! Ported from `src/rules/hook-matcher.ts` at sha256:d78639afe175, held to its vectors.
//!
//! How a hook's `matcher` is evaluated (hooks.md, "Matcher patterns"). The characters a matcher
//! holds decide how it reads:
//!
//! - `"*"`, `""` or omitted: matches every occurrence of the event;
//! - only exact-match characters: an exact string, or a list of exact strings;
//! - any other character: a JavaScript regular expression, tested unanchored
//!   (`RegExp.prototype.test`, so it succeeds on a match anywhere in the value).
//!
//! `FileChanged` and `StopFailure` use the narrower `narrow` set, so a hyphen, space or comma sends
//! their matcher to the regular-expression path and only `|` separates alternatives. Every other
//! event with matcher support uses `standard`. Which value an event is matched against, and that an
//! event without matcher support ignores the matcher, is the caller's (hooks/select).
//!
//! A matcher is read once per mode and its selector kept (`memo.rs`), as the TypeScript kept it.

use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};

use super::memo::{LIMIT, Memo, memoize};

use crate::js::regexp::RegExp;
use crate::js::trim;
#[cfg(any(test, feature = "conformance"))]
use crate::js::{JsValue, string_of};

/// Which grammar a matcher is read with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatcherMode {
    /// `standard`.
    Standard,
    /// `narrow`.
    Narrow,
}

struct Grammar {
    /// A matcher made only of these characters is an exact string or list.
    exact: &'static Literal,
    /// What separates the alternatives of such a list.
    separator: &'static Literal,
}

/// A regular expression of the module's own, a literal in the TypeScript: compiled once.
type Literal = LazyLock<Option<RegExp>>;

static STANDARD_EXACT: Literal = LazyLock::new(|| RegExp::new(r"^[A-Za-z0-9_\- ,|]+$", "").ok());
static STANDARD_SEPARATOR: Literal = LazyLock::new(|| RegExp::new("[|,]", "").ok());
static NARROW_EXACT: Literal = LazyLock::new(|| RegExp::new("^[A-Za-z0-9_|]+$", "").ok());
static NARROW_SEPARATOR: Literal = LazyLock::new(|| RegExp::new(r"\|", "").ok());

const STANDARD: Grammar = Grammar {
    exact: &STANDARD_EXACT,
    separator: &STANDARD_SEPARATOR,
};
const NARROW: Grammar = Grammar {
    exact: &NARROW_EXACT,
    separator: &NARROW_SEPARATOR,
};

const MATCH_ALL: [&str; 2] = ["", "*"];

/// The value a list alternative is compared with: surrounding whitespace is optional.
fn alternatives(matcher: &str, separator: &Literal) -> Vec<String> {
    separator
        .as_ref()
        .map(|separator| separator.split(matcher))
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|alternative| trim(&alternative).to_owned())
        // Judgment (spec/judgments.md): an empty alternative such as the tail of `Edit|` names nothing.
        .filter(|alternative| !alternative.is_empty())
        .collect()
}

/// How a matcher selects: the names of its list, or its pattern compiled (`None`: a pattern that
/// does not compile matches nothing, judgment).
#[derive(Clone)]
enum Selector {
    Names(Arc<Vec<String>>),
    Pattern(Option<Arc<RegExp>>),
}

impl Selector {
    /// Whether it selects `value`: JavaScript's `RegExp.prototype.test` for a pattern.
    fn selects(&self, value: &str) -> bool {
        match self {
            Self::Names(names) => names.iter().any(|name| name == value),
            Self::Pattern(compiled) => compiled.as_ref().is_some_and(|it| it.test_shared(value)),
        }
    }
}

fn selector_of(grammar: &Grammar, matcher: &str) -> Selector {
    if !grammar
        .exact
        .as_ref()
        .is_some_and(|exact| exact.test_shared(matcher))
    {
        return Selector::Pattern(RegExp::new(matcher, "").ok().map(Arc::new));
    }
    Selector::Names(Arc::new(alternatives(matcher, grammar.separator)))
}

fn standard_selector(matcher: &str) -> Selector {
    selector_of(&STANDARD, matcher)
}

fn narrow_selector(matcher: &str) -> Selector {
    selector_of(&NARROW, matcher)
}

/// Each mode's selectors, by matcher: a matcher is read once, not again for every dispatch.
static SELECTORS: [(MatcherMode, LazyLock<Memo<Selector>>); 2] = [
    (
        MatcherMode::Standard,
        LazyLock::new(|| memoize(standard_selector, LIMIT)),
    ),
    (
        MatcherMode::Narrow,
        LazyLock::new(|| memoize(narrow_selector, LIMIT)),
    ),
];

/// The selector of `matcher` in `mode`.
fn selector(matcher: &str, mode: MatcherMode) -> Option<Selector> {
    SELECTORS
        .iter()
        .find(|(each, _)| *each == mode)
        .map(|(_, memo)| memo.get(matcher))
}

/// Whether `matcher` selects `value`. A match-all matcher selects even an event that has no value
/// to filter on; any other matcher needs a value (judgment: it matches nothing without one).
#[must_use]
pub fn matches_matcher(matcher: Option<&str>, value: Option<&str>, mode: MatcherMode) -> bool {
    let Some(matcher) = matcher.filter(|matcher| !MATCH_ALL.contains(matcher)) else {
        return true;
    };
    let Some(value) = value else {
        return false;
    };
    selector(matcher, mode).is_some_and(|selector| selector.selects(value))
}

/// `matchesMatcher` as the TypeScript ran it on any value an input holds, a schema-failing one
/// included: no list holds a value that is not a string, and a pattern tests `String(value)`.
#[cfg(any(test, feature = "conformance"))]
fn matches_any_value(matcher: Option<&str>, value: &JsValue, mode: MatcherMode) -> bool {
    match value {
        JsValue::Undefined => matches_matcher(matcher, None, mode),
        JsValue::String(text) => matches_matcher(matcher, Some(text), mode),
        other @ (JsValue::Null
        | JsValue::Bool(_)
        | JsValue::Number(_)
        | JsValue::Array(_)
        | JsValue::Object(_)) => {
            let Some(matcher) = matcher.filter(|matcher| !MATCH_ALL.contains(matcher)) else {
                return true;
            };
            // No list holds a value that is not a string; a pattern tests `String(value)`.
            matches!(selector(matcher, mode), Some(Selector::Pattern(compiled))
                if compiled.as_ref().is_some_and(|it| it.test_shared(&string_of(other))))
        }
    }
}

crate::registry::exports! {
    "rules/hook-matcher" {
        "matchesMatcher" => ok |matcher: Option<String>, value: JsValue, mode: Option<MatcherMode>| matches_any_value(matcher.as_deref(), &value, mode.unwrap_or(MatcherMode::Standard));
    }
}

#[cfg(test)]
mod tests {
    use super::{JsValue, MatcherMode, matches_any_value, matches_matcher};

    #[test]
    fn reads_lists_and_patterns() {
        let standard = MatcherMode::Standard;
        assert!(matches_matcher(
            Some(" Edit | Write "),
            Some("Write"),
            standard
        ));
        assert!(!matches_matcher(
            Some("Edit|Write"),
            Some("NotebookEdit"),
            standard
        ));
        assert!(matches_matcher(
            Some("mcp__.*__write.*"),
            Some("mcp__fs__write"),
            standard
        ));
        assert!(matches_matcher(
            Some("(?<=Note)book"),
            Some("Notebook"),
            standard
        ));
        assert!(!matches_matcher(Some("Edit("), Some("Edit("), standard));
        assert!(matches_matcher(
            Some("a,b"),
            Some("x a,b y"),
            MatcherMode::Narrow
        ));
        assert!(!matches_matcher(Some("Bash"), None, standard));
        // `matchesMatcher('5', 5)` and `matchesMatcher('^5$', 5)` in Bun: false, true.
        let five = JsValue::Number(5.0);
        assert!(!matches_any_value(Some("5"), &five, standard));
        assert!(matches_any_value(Some("^5$"), &five, standard));
        assert!(matches_any_value(Some("*"), &JsValue::Null, standard));
        assert!(matches_any_value(Some("^null$"), &JsValue::Null, standard));
        assert!(matches_matcher(None, None, standard));
    }
}
