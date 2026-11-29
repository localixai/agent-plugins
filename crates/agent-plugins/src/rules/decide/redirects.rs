//! Ported from `src/rules/decide/redirects.ts` at sha256:2ab275ac6b99, held to its vectors.

use super::context::DecideContext;
use super::protected_paths::is_protected_path;
use super::scope::in_scope;
use crate::js::{JsObject, JsValue, slice_code_units};
use crate::rules::bash::split::scan_command;
use crate::rules::bash::words::{RedirectKind, ShellCommand, ShellWord};
use crate::rules::evaluate::evaluate_rules;
use crate::rules::path::posix::{HostPaths, absolute_path};
use crate::rules::types::{PathContext, PermissionBehavior, PreparedCall};

mod shapes;

pub use shapes::{NO_REDIRECTS, RedirectFacts, Target, TargetKind, TargetSource};

/// The directions of each redirection: `<>` both reads and writes; descriptors and here-documents
/// name no file.
const fn directions_of(kind: RedirectKind) -> &'static [TargetKind] {
    match kind {
        RedirectKind::Output => &[TargetKind::Output],
        RedirectKind::Input => &[TargetKind::Input],
        RedirectKind::Both => &[TargetKind::Input, TargetKind::Output],
        RedirectKind::Descriptor | RedirectKind::Here => &[],
    }
}

const NO_FILE: &str = "/dev/null";

fn redirects_in(command: &ShellCommand, after_cd: bool) -> Vec<Target> {
    let mut targets = Vec::new();
    for redirect in &command.redirects {
        let named = redirect
            .target
            .as_ref()
            .filter(|target| target.value != NO_FILE);
        let Some(target) = named else { continue };
        for kind in directions_of(redirect.kind) {
            targets.push(Target::new(target, *kind, after_cd, TargetSource::Redirect));
        }
    }
    targets
}

/// The files a `tee` writes: its operands that are not options.
fn tee_targets(command: &ShellCommand, after_cd: bool) -> Vec<Target> {
    if command.words.first().map(|word| word.value.as_str()) != Some("tee") {
        return Vec::new();
    }
    command
        .words
        .iter()
        .skip(1)
        .filter(|word| !word.value.starts_with('-') && word.value != NO_FILE)
        .map(|word| Target::new(word, TargetKind::Output, after_cd, TargetSource::Tee))
        .collect()
}

/// The files a command's redirections and `tee`s read or write, in the order they run.
#[must_use]
pub fn redirect_targets(command: &str) -> Vec<Target> {
    let mut after_cd = false;
    let mut targets = Vec::new();
    for subcommand in &scan_command(command, None).commands {
        targets.extend(redirects_in(subcommand, after_cd));
        targets.extend(tee_targets(subcommand, after_cd));
        after_cd = after_cd
            || subcommand
                .words
                .first()
                .is_some_and(|word| word.value == "cd");
    }
    targets
}

fn relative_after_cd(text: &str, after_cd: bool) -> bool {
    after_cd && !text.starts_with('/') && !text.starts_with('~')
}

/// What differs between the two directions: the rules that judge the file, and when its text is
/// not enough.
struct Direction {
    tool: &'static str,
    unsure: fn(&str, bool) -> bool,
    checks_protected: bool,
}

const fn directions(kind: TargetKind) -> Direction {
    match kind {
        TargetKind::Output => Direction {
            tool: "Edit",
            unsure: |text, after_cd| text.starts_with('~') || relative_after_cd(text, after_cd),
            checks_protected: true,
        },
        TargetKind::Input => Direction {
            tool: "Read",
            unsure: relative_after_cd,
            checks_protected: false,
        },
    }
}

/// The absolute path of a target, or `None` when a variable or substitution hides it.
#[must_use]
pub fn literal_of(word: &ShellWord, paths: &PathContext) -> Option<String> {
    (!word.expands).then(|| absolute_path(&word.value, &HostPaths::from(paths)))
}

/// What the rules say about a file as the tool would see it, and whether a rule naming paths
/// allowed it.
#[derive(Default)]
struct RuleSays {
    behavior: Option<PermissionBehavior>,
    path_allowed: bool,
}

fn rule_says(literal: Option<&str>, tool: &str, ctx: &DecideContext) -> Result<RuleSays, String> {
    let Some(literal) = literal else {
        return Ok(RuleSays::default());
    };
    let input = JsObject::from([("file_path".to_owned(), JsValue::from(literal))]);
    let call = PreparedCall::of(tool, JsValue::Object(input));
    let verdict = evaluate_rules(&ctx.rules, &call, &ctx.match_context)?;
    // Oracle 2.1.322: a bare `Read` or `Edit` allow does not cover a Bash command's file outside.
    let path_allowed = verdict.behavior == Some(PermissionBehavior::Allow)
        && verdict.rule.is_some_and(|rule| rule.specifier.is_some());
    Ok(RuleSays {
        behavior: verdict.behavior,
        path_allowed,
    })
}

/// `sub/..`, `/tmp/../etc`: "may follow a symlink outside the working directory" (oracle 2.1.322).
fn is_name(segment: &str) -> bool {
    !segment.is_empty() && segment != "." && segment != ".."
}
fn traverses_after_directory(text: &str) -> bool {
    let segments: Vec<&str> = text.split('/').collect();
    segments.iter().enumerate().any(|(at, segment)| {
        *segment == ".."
            && segments
                .get(..at)
                .unwrap_or_default()
                .iter()
                .any(|s| is_name(s))
    })
}

/// The directory a glob operand lists (`/etc/*` is `/etc`), the operand itself otherwise.
fn listed_text(word: &ShellWord) -> String {
    if !word.globs {
        return word.value.clone();
    }
    let head = match word.value.find(['*', '?', '[']) {
        Some(at) => word.value.get(..at).unwrap_or_default().to_owned(),
        // `search` answers -1, and `slice(0, -1)` is every code unit but the last.
        None => {
            let last = word.value.encode_utf16().count().saturating_sub(1);
            slice_code_units(&word.value, 0, Some(last))
        }
    };
    match head.rfind('/') {
        None => ".".to_owned(),
        Some(0) => "/".to_owned(),
        Some(cut) => head.get(..cut).unwrap_or_default().to_owned(),
    }
}

/// How a target of each source is judged (`TargetSource`).
struct SourceJudgment {
    /// The text the rules read: an operand glob is judged by the directory it lists.
    text: fn(&ShellWord) -> String,
    /// Whether the text alone needs approval, before any rule; `literal` is `None` when it
    /// expands.
    unsure: fn(&Target, Option<&str>) -> bool,
    /// A file outside the working directories needs approval unless a path rule allows it.
    checks_outside: bool,
    /// An output target is checked against the protected paths.
    checks_protected: bool,
    /// An output target in scope with no `Edit` allow is an edit, for a mode that accepts one.
    edits_in_scope: bool,
}

fn redirect_unsure(target: &Target, literal: Option<&str>) -> bool {
    literal.is_none()
        || target.word.globs
        || (directions(target.kind).unsure)(&target.word.value, target.after_cd)
}

const REDIRECTED: SourceJudgment = SourceJudgment {
    text: |word| word.value.clone(),
    unsure: redirect_unsure,
    checks_outside: true,
    checks_protected: true,
    edits_in_scope: true,
};

const UNCHECKED: SourceJudgment = SourceJudgment {
    text: |word| word.value.clone(),
    unsure: |_, _| false,
    checks_outside: false,
    checks_protected: false,
    edits_in_scope: false,
};

const fn sources(source: TargetSource) -> SourceJudgment {
    match source {
        TargetSource::Redirect => REDIRECTED,
        TargetSource::Tee => SourceJudgment {
            edits_in_scope: false,
            ..REDIRECTED
        },
        TargetSource::Operand => SourceJudgment {
            text: listed_text,
            unsure: |target, literal| {
                literal.is_none() || traverses_after_directory(&target.word.value)
            },
            checks_outside: true,
            ..UNCHECKED
        },
        TargetSource::Unchecked => UNCHECKED,
    }
}

/// The absolute file a target names as its source reads it, and what the rules and the text say
/// of it: `{ literal, behavior, approval }`.
type Located = (Option<String>, Option<PermissionBehavior>, bool);

fn located(target: &Target, ctx: &DecideContext) -> Result<Located, String> {
    let paths = ctx.paths();
    let source = sources(target.source);
    let literal = (!target.word.expands)
        .then(|| absolute_path(&(source.text)(&target.word), &HostPaths::from(paths)));
    let says = rule_says(literal.as_deref(), directions(target.kind).tool, ctx)?;
    let outside = source.checks_outside
        && literal
            .as_deref()
            .is_some_and(|literal| !in_scope(literal, paths))
        && !says.path_allowed;
    let approval = says.behavior == Some(PermissionBehavior::Ask)
        || (source.unsure)(target, literal.as_deref())
        || outside;
    Ok((literal, says.behavior, approval))
}

/// What one target needs: a denial, an approval, a protected write, a write in scope, or nothing.
fn judge_target(target: &Target, ctx: &DecideContext) -> Result<RedirectFacts, String> {
    let (literal, behavior, approval) = located(target, ctx)?;
    let source = sources(target.source);
    let writes = directions(target.kind).checks_protected && source.checks_protected;
    Ok(RedirectFacts {
        denied: behavior == Some(PermissionBehavior::Deny),
        approval,
        in_scope_write: !approval
            && writes
            && source.edits_in_scope
            && behavior != Some(PermissionBehavior::Allow),
        protected_write: writes
            && literal
                .as_deref()
                .is_some_and(|path| is_protected_path(path, ctx.paths(), ctx.options())),
    })
}

/// A path the host's symlink check resolved, outside the working directories and no path rule
/// allowing it.
fn resolved_outside(path: &str, ctx: &DecideContext) -> Result<bool, String> {
    Ok(!in_scope(path, ctx.paths())
        && !rule_says(Some(path), "Read", ctx)?.path_allowed
        && !rule_says(Some(path), "Edit", ctx)?.path_allowed)
}

/// What the files a Bash command names and redirects to ask of the permission check (`targets`,
/// from `commandTargets`). Where the host's symlink check says a named file leads (`resolved`) is
/// judged as a named file outside: "Each path also goes through the symlink check".
///
/// # Errors
///
/// What a rule's matcher throws.
pub fn target_facts(
    targets: &[Target],
    ctx: &DecideContext,
    resolved: &[String],
) -> Result<RedirectFacts, String> {
    let judged = targets
        .iter()
        .map(|target| judge_target(target, ctx))
        .collect::<Result<Vec<_>, _>>()?;
    let names = targets
        .iter()
        .any(|target| sources(target.source).checks_outside);
    let approval = judged.iter().any(|fact| fact.approval);
    let mut resolved_out = false;
    for path in resolved.iter().filter(|_| names && !approval) {
        resolved_out = resolved_outside(path, ctx)?;
        if resolved_out {
            break;
        }
    }
    Ok(RedirectFacts {
        denied: judged.iter().any(|fact| fact.denied),
        approval: approval || resolved_out,
        protected_write: judged.iter().any(|fact| fact.protected_write),
        in_scope_write: judged.iter().any(|fact| fact.in_scope_write),
    })
}

crate::registry::exports! {
    "rules/decide/redirects" {
        "redirectTargets" => ok |command: String| redirect_targets(&command);
        "literalOf" => ok |word: ShellWord, paths: PathContext| literal_of(&word, &paths);
        "targetFacts" => fallible |targets: Vec<Target>, ctx: DecideContext, resolved: Option<Vec<String>>| target_facts(&targets, &ctx, &resolved.unwrap_or_default());
    }
}
