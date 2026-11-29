//! Ported from `src/hooks/verdict/exited.ts` at sha256:c367bad4f148, held to its vectors.
//!
//! A run that ended with an exit code (hooks.md, "Exit code output"): the table of stdout against
//! exit code, with the events' own rules on top.

use super::debug_lines::{Subject, plain_text_note, unrecognized_keys_note, with_notes};
use super::exit_codes::{Cell, ExitClass, exit_class_of, exit_table};
use super::exit2::{Exit2Rule, StderrChannel, exit2_rule, ignored};
use super::notices::{
    NO_STDERR, NON_BLOCKING_STATUS, first_line, handler_label, hook_error, hook_name,
};
use super::on_failure::{Failure, FailureCause};
use super::plain_stdout::plain_stdout;
use super::stdout_kind::{StdoutReading, read_stdout};
use super::suspect_capture::suspect_capture;
use super::types::ParseResult;
use crate::hooks::handlers::context::ExitedRun;
use crate::js::{JsObject, JsValue, trim};

mod exits;
use exits::{exit_other, exit0, exit2};

/// Everything the three exit-code readers share.
struct Read<'a> {
    subject: &'a Subject,
    run: &'a ExitedRun,
    reading: StdoutReading,
    output: Option<JsObject>,
    problem: Option<String>,
    cell: Cell,
    rule: Exit2Rule,
}

fn base(subject: &Subject) -> JsObject {
    JsObject::from_iter([
        ("handler".to_owned(), subject.entry.clone()),
        ("issues".to_owned(), JsValue::Array(vec![])),
    ])
}

/// "WorktreeCreate: a command hook can't return JSON, because Claude Code reads its stdout as the
/// worktree path."
const PATH_EVENTS: [&str; 1] = ["WorktreeCreate"];

fn is_command(subject: &Subject) -> bool {
    subject.handler().contains_key("command")
}

fn reads_path(subject: &Subject) -> bool {
    PATH_EVENTS.contains(&subject.event.as_str()) && is_command(subject)
}

/// `/No such file or directory/i`: without `u`, `i` folds ASCII letters only.
fn missing_file(stderr: &str) -> bool {
    stderr
        .to_ascii_lowercase()
        .contains("no such file or directory")
}

fn line_for(subject: &Subject, text: &str) -> String {
    hook_error(
        &hook_name(&subject.event, subject.tool_name.as_deref()),
        &handler_label(&subject.handler()),
        text,
    )
}

/// A failure of the output: it cannot be parsed or fails validation.
fn invalid_output(read: &Read<'_>) -> Failure {
    let text = read
        .problem
        .clone()
        .unwrap_or_else(|| "the output is not valid".to_owned());
    Failure {
        cause: FailureCause::InvalidOutput,
        detail: text.clone(),
        text,
    }
}

fn other_exit(read: &Read<'_>) -> Failure {
    let line = first_line(&read.run.stderr);
    let shown = if line.is_empty() { NO_STDERR } else { &line };
    Failure {
        cause: FailureCause::OtherExit,
        text: format!("{NON_BLOCKING_STATUS} {shown}"),
        detail: read.run.stderr.clone(),
    }
}

const HOOK_SPECIFIC_OUTPUT: &str = "hookSpecificOutput";

/// "Claude Code applies your `hookSpecificOutput` when your hook exits 0, and ignores it on any
/// other exit code": only that field is dropped, `systemMessage` and `continue` still count.
fn without_specific(output: &JsObject) -> Option<JsObject> {
    let rest: JsObject = output
        .iter()
        .filter(|(key, _)| *key != HOOK_SPECIFIC_OUTPUT)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    (!rest.is_empty()).then_some(rest)
}

/// The output counts only when the table says its fields do, and the event reads it on this
/// code.
fn applied_output(read: &Read<'_>, exit_class: ExitClass) -> Option<JsObject> {
    let output = read.output.as_ref()?;
    if read.cell.fields == super::exit_codes::Fields::None {
        return None;
    }
    if read.rule.output_only_on_exit0 && exit_class != ExitClass::Zero {
        without_specific(output)
    } else {
        Some(output.clone())
    }
}

fn success(read: &Read<'_>, exit_class: ExitClass) -> JsObject {
    let subject = read.subject;
    let kind = plain_stdout().get(subject.event.as_str()).copied();
    let mut verdict = base(subject);
    verdict.insert("status".to_owned(), JsValue::from("success"));
    verdict.insert("succeeded".to_owned(), JsValue::Bool(true));
    if let Some(applied) = applied_output(read, exit_class) {
        verdict.insert("output".to_owned(), JsValue::Object(applied));
    }
    if let Some(kind) = kind.filter(|_| {
        exit_class == ExitClass::Zero && read.output.is_none() && !read.reading.text.is_empty()
    }) {
        let plain = JsObject::from_iter([
            ("text".to_owned(), JsValue::from(read.reading.text.as_str())),
            ("as".to_owned(), JsValue::from(kind)),
        ]);
        verdict.insert("plainText".to_owned(), JsValue::Object(plain));
    }
    if reads_path(subject) {
        verdict.insert("stdout".to_owned(), JsValue::from(read.run.stdout.as_str()));
    }
    if subject.effects_ignored {
        verdict.insert("effectsIgnored".to_owned(), JsValue::Bool(true));
    }
    verdict
}

fn exit_reader(exit_class: ExitClass) -> fn(&Read<'_>) -> JsObject {
    match exit_class {
        ExitClass::Zero => exit0,
        ExitClass::Two => exit2,
        ExitClass::Other => exit_other,
    }
}

const fn class_name(exit_class: ExitClass) -> &'static str {
    match exit_class {
        ExitClass::Zero => "zero",
        ExitClass::Two => "two",
        ExitClass::Other => "other",
    }
}

/// What the stdout is, against the output schema: the row of the table it falls in.
struct Classified {
    output: Option<JsObject>,
    problem: Option<String>,
    stdout_class: &'static str,
}

fn classify(reading: &StdoutReading, checked: Option<&ParseResult>) -> Classified {
    let output = checked.and_then(|checked| checked.output.clone());
    let unchecked = reading.json.is_some() && output.is_none();
    let problem = reading
        .parse_failure
        .clone()
        .or_else(|| checked.and_then(|checked| checked.failure.clone()))
        .or_else(|| unchecked.then(|| "the output failed validation".to_owned()));
    let stdout_class = match (&problem, &output) {
        (Some(_), _) => "json-invalid",
        (None, Some(_)) => "json-valid",
        (None, None) => "plain",
    };
    Classified {
        output,
        problem,
        stdout_class,
    }
}

/// The debug lines of the reading: stdout of an exit 0 read as plain text (a `WorktreeCreate`
/// command hook's stdout is a path, never JSON, so it gets none), and keys a valid output had that
/// the schema does not name.
fn notes_of(
    subject: &Subject,
    exit_class: ExitClass,
    reading: &StdoutReading,
    unrecognized: Option<&[String]>,
) -> Vec<crate::format::issues::PluginIssue> {
    let mut notes =
        if exit_class == ExitClass::Zero && !reads_path(subject) && reading.json.is_none() {
            plain_text_note(subject, &reading.text)
        } else {
            vec![]
        };
    notes.extend(unrecognized_keys_note(subject, unrecognized));
    notes
}

/// What a run that ended with an exit code comes to.
pub fn interpret_exited(subject: &Subject, run: &ExitedRun) -> JsObject {
    let exit_class = exit_class_of(f64::from(run.exit_code));
    // Exit 2 blocks on its own; any other run whose capture is suspect is refused.
    if run.output_held_open == Some(true) && exit_class != ExitClass::Two {
        return suspect_capture(subject);
    }
    let reading = if reads_path(subject) {
        StdoutReading {
            text: trim(&run.stdout).to_owned(),
            json: None,
            parse_failure: None,
        }
    } else {
        read_stdout(&run.stdout)
    };
    let checked = reading
        .json
        .as_ref()
        .map(|json| subject.parse(&subject.event, json));
    let Classified {
        output,
        problem,
        stdout_class,
    } = classify(&reading, checked.as_ref());
    let table = exit_table();
    let Some(cell) = table
        .get(class_name(exit_class))
        .and_then(|row| row.get(stdout_class))
        .copied()
    else {
        return base(subject);
    };
    let unrecognized = checked.and_then(|checked| checked.unrecognized_keys);
    let read = Read {
        subject,
        run,
        reading,
        output,
        problem,
        cell,
        rule: exit2_rule(&subject.event).unwrap_or(ignored(StderrChannel::Discarded)),
    };
    let verdict = exit_reader(exit_class)(&read);
    let notes = notes_of(subject, exit_class, &read.reading, unrecognized.as_deref());
    with_notes(verdict, &notes)
}
