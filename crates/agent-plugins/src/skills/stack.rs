//! Ported from `src/skills/stack.ts` at sha256:ae247062d2bd, held to its vectors.
//!
//! Several skills in one message (skills.md, "Stack several skills in one message"): at the terminal
//! prompt `/write-tests /fix-issue 123` loads both skills and passes `123` to each. "Claude Code
//! expands the first skill plus up to five more stacked after it. Expansion stops at the first token
//! that isn't an inline user-invocable skill": a skill that runs as a forked subagent, or one whose
//! arguments may start with another command, ends it, and that token and everything after become the
//! argument text for every expanded skill. `readSkillMentions` finds the words; this decides which
//! of them are skills of the session that may be stacked.
//!
//! The catalog is a `StackCatalog`: the host's `SkillLookup` given to `stackSkills` (`skills/lookup`),
//! or the core's own rows (`host/session-mentions`). Its `names` are read once per call.

use serde::{Deserialize, Serialize};

use super::invocation::{Invocable, invocation_policy};
use super::mention::{MentionOptions, SkillMention, is_leading, read_skill_mentions};
use super::visibility::SkillOverrides;
use crate::js::JsValue;
use crate::js::Set;

/// How a stack is read.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackOptions {
    /// True at the terminal prompt (the default); through the Agent SDK or `claude -p` only the
    /// first skill loads.
    #[serde(default)]
    pub interactive: Option<bool>,
    /// The `skillOverrides` in force.
    #[serde(default)]
    pub overrides: Option<SkillOverrides>,
    /// The commands whose arguments may start with another command (`/loop`): "expansion ends
    /// there". The kit knows no bundled command, so the host names them.
    #[serde(default)]
    pub takes_command_arguments: Option<Set<String>>,
}

/// The skills a message starts with.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stack {
    /// The skills to expand, in the order typed: the first, then the ones stacked after it.
    pub skills: Vec<JsValue>,
    /// The text after the last expanded skill: passed as `$ARGUMENTS` to each of them.
    pub arguments: String,
    /// Every mention of the message as written: the direct and stacked ones, then the named ones.
    pub mentions: Vec<SkillMention>,
}

/// Whether a skill may be stacked after another: inline (no `context: fork`), user-invocable, not
/// open-ended.
fn stackable_after(options: &StackOptions, row: &JsValue) -> bool {
    let Some(invocable) = row.get("invocable") else {
        return false;
    };
    let inline = matches!(invocable.get("context"), None | Some(JsValue::Undefined));
    let Ok(skill) = Invocable::deserialize(invocable.clone()) else {
        return false;
    };
    let overrides = options.overrides.clone().unwrap_or_default();
    let open_ended = options
        .takes_command_arguments
        .as_ref()
        .is_some_and(|commands| commands.members.contains(&skill.command));
    inline && invocation_policy(&skill, &overrides).user && !open_ended
}

/// The catalog a message is read against (`SkillLookup`).
pub trait StackCatalog {
    /// `find(name)`: the row a name invokes, or `undefined`.
    fn find(&self, name: &str) -> JsValue;
    /// `names`: every name that invokes a row.
    fn names(&self) -> Vec<String>;
}

fn arguments_of(mention: &SkillMention) -> &str {
    match mention {
        SkillMention::Direct { arguments, .. } | SkillMention::Stacked { arguments, .. } => {
            arguments
        }
        SkillMention::Named { .. } => "",
    }
}

pub(crate) fn command_of(mention: &SkillMention) -> &str {
    match mention {
        SkillMention::Direct { command, .. }
        | SkillMention::Stacked { command, .. }
        | SkillMention::Named { command } => command,
    }
}

/// The skills a message starts with and the argument text they share. No skills when the message
/// does not start with a name of the catalog; the host then treats it as text.
#[must_use]
pub fn stack_skills(message: &str, catalog: &dyn StackCatalog, options: &StackOptions) -> Stack {
    let stackable = |name: &str| {
        let row = catalog.find(name);
        !matches!(row, JsValue::Undefined) && stackable_after(options, &row)
    };
    let names = catalog.names();
    let mentions = read_skill_mentions(
        message,
        &MentionOptions {
            interactive: options.interactive,
            stackable: Some(&stackable),
            names: Some(&names),
        },
    );
    let leading: Vec<&SkillMention> = mentions
        .iter()
        .filter(|mention| is_leading(mention))
        .collect();
    let mut skills = Vec::new();
    for mention in &leading {
        let row = catalog.find(command_of(mention));
        if !matches!(row, JsValue::Undefined) {
            skills.push(row);
        }
    }
    let arguments = match leading.first() {
        Some(first) if skills.len() == leading.len() => arguments_of(first).to_owned(),
        _ => {
            skills.clear();
            String::new()
        }
    };
    Stack {
        skills,
        arguments,
        mentions,
    }
}
