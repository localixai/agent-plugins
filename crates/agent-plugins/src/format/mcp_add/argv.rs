//! Part of the port of `src/format/mcp-add.ts`: reading the command line into its flags.

use super::{ENV_FLAGS, HEADER_FLAGS, SWITCHES, VALUE_FLAGS, WHERE};
use crate::format::issues::{PluginIssue, error};
use crate::js::{JsObject, in_property_order};
use indexmap::IndexMap;

/// The argument list as read.
#[derive(Default)]
pub(super) struct Parsed {
    pub(super) values: IndexMap<&'static str, String>,
    pub(super) headers: Vec<String>,
    pub(super) env: JsObject,
    pub(super) flags: Vec<String>,
    pub(super) positionals: Vec<String>,
    pub(super) after: Option<Vec<String>>,
    pub(super) problems: Vec<PluginIssue>,
}

pub(super) fn long_name(token: &str) -> Option<&'static str> {
    VALUE_FLAGS
        .iter()
        .find(|(long, short)| token == *long || Some(token) == *short)
        .map(|(long, _)| *long)
}

pub(super) fn problem(message: &str) -> PluginIssue {
    error(WHERE, message)
}

/// Takes a flag that has a value; returns the index of the last token it used.
pub(super) fn take_value(argv: &[String], at: usize, out: &mut Parsed) -> usize {
    let token = argv.get(at).map_or("", String::as_str);
    match (argv.get(at + 1), long_name(token)) {
        (None, _) => out
            .problems
            .push(problem(&format!("{token} needs a value"))),
        (Some(next), None) => out.headers.push(next.clone()),
        (Some(next), Some(long)) => {
            out.values.insert(long, next.clone());
        }
    }
    at + 1
}

/// `KEY=value`: the first `=` splits, so a value keeps its own.
pub(super) fn pair(text: &str) -> Option<(&str, &str)> {
    text.split_once('=').filter(|(key, _)| !key.is_empty())
}

pub(super) fn add_pair(out: &mut Parsed, text: &str) {
    if let Some((key, value)) = pair(text) {
        out.env.insert(key.to_owned(), value.into());
        return;
    }
    let hint = format!(
        "if \"{text}\" is the server name, put another option such as --transport stdio between --env and the name"
    );
    let message = format!("--env takes KEY=value pairs and \"{text}\" is not one: {hint}");
    out.problems.push(problem(&message));
}

/// Takes `--env` and the `KEY=value` pairs that follow it.
pub(super) fn take_env(argv: &[String], at: usize, out: &mut Parsed) -> usize {
    let mut last = at;
    while let Some(next) = argv.get(last + 1).filter(|next| !next.starts_with('-')) {
        add_pair(out, next);
        last += 1;
    }
    last
}

/// Takes a switch, an unknown option or a positional.
pub(super) fn take_other(argv: &[String], at: usize, out: &mut Parsed) -> usize {
    let token = argv.get(at).map_or("", String::as_str);
    if SWITCHES.contains(&token) {
        if !out.flags.iter().any(|flag| flag == token) {
            out.flags.push(token.to_owned());
        }
    } else if token.starts_with('-') {
        let message = format!("Unknown option {token}: put the server's own flags after --");
        out.problems.push(problem(&message));
    } else {
        out.positionals.push(token.to_owned());
    }
    at
}

pub(super) fn take(argv: &[String], at: usize, out: &mut Parsed) -> usize {
    let token = argv.get(at).map_or("", String::as_str);
    if long_name(token).is_some() || HEADER_FLAGS.contains(&token) {
        return take_value(argv, at, out);
    }
    if ENV_FLAGS.contains(&token) {
        take_env(argv, at, out)
    } else {
        take_other(argv, at, out)
    }
}

/// Reads the argument list: flags anywhere before `--`, positionals in order, the rest after `--`.
pub(super) fn parse(argv: &[String]) -> Parsed {
    let mut out = Parsed::default();
    let mut at = 0;
    while let Some(token) = argv.get(at) {
        if token == "--" {
            out.after = Some(argv.get(at + 1..).unwrap_or_default().to_vec());
            break;
        }
        at = take(argv, at, &mut out) + 1;
    }
    out.env = in_property_order(std::mem::take(&mut out.env));
    out
}
