//! Ported from `src/skills/mention.ts` at sha256:4cce92f40491, held to its vectors.
//!
//! Where a message names a skill (skills.md, "Control who invokes a skill", "Where you write the
//! skill's name"). A name at the start runs the skill directly; after plain text, "as a separate word
//! with no punctuation attached", it only counts as the user's permission for that message. The
//! reader finds the words; whether a skill of that name exists, and may run (`checkInvocation`), is
//! the host's next step.
//!
//! "Stack several skills in one message": at the terminal prompt `/write-tests /fix-issue 123` loads
//! both skills and passes `123` to each; the first plus up to five more are expanded, and expansion
//! stops at the first token that is not an inline user-invocable skill. Through `-p` or the Agent SDK
//! only the first skill loads, with the rest of the line as its arguments.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::js::{Pattern, SPACE_CLASS, regex_test, trim, trim_start};

/// A mention of a skill in a message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "lowercase")]
pub enum SkillMention {
    /// The message starts with it: the skill runs.
    Direct {
        /// The skill's command.
        command: String,
        /// The rest of the line.
        arguments: String,
    },
    /// A skill stacked after the direct one: it gets the same trailing `arguments`.
    Stacked {
        /// The skill's command.
        command: String,
        /// The rest of the line.
        arguments: String,
    },
    /// Named after plain text: the user's permission for that message.
    Named {
        /// The skill's command.
        command: String,
    },
}

/// A mention that starts the message (`LeadingMention`): the skill runs.
#[must_use]
pub const fn is_leading(mention: &SkillMention) -> bool {
    !matches!(mention, SkillMention::Named { .. })
}

/// "The first skill plus up to five more stacked after it".
const MAX_STACKED_SKILLS: usize = 6;

/// `MentionOptions`.
#[derive(Clone, Copy, Default)]
pub struct MentionOptions<'a> {
    /// True at the terminal prompt (the default); false through `-p` or the Agent SDK: only the
    /// first skill loads.
    pub interactive: Option<bool>,
    /// Whether a command is an inline, user-invocable skill: a name that is not (a forked skill
    /// such as `/code-review`, `/loop`, an unknown name) ends the stack and starts the arguments.
    /// Absent: every name qualifies, so the host should pass it.
    pub stackable: Option<&'a dyn Fn(&str) -> bool>,
    /// The names the session lists, so a directory-qualified name (`/apps/web:deploy`,
    /// `/b/cli:verify`) is one word although it holds `/`: a word that is exactly `/<a listed
    /// name>` is a mention.
    pub names: Option<&'a [String]>,
}

/// A word that is a skill name and nothing else: letters, digits, `_`, `-` and the plugin `:`. Any
/// other character in the word is "punctuation attached" (`/deploy,`, `/usr/bin`) and the word is
/// not a mention. Judgment: the docs give the rule, not the alphabet of a name.
static NAME_WORD: Pattern = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}_:-]+$").ok());
/// `/\S+/gu`.
static WORD: Pattern = LazyLock::new(|| Regex::new(&format!("[^{SPACE_CLASS}]+")).ok());

/// `[...text.matchAll(WORD)]`: each word with where it ends.
fn words_of(text: &str) -> Vec<(&str, usize)> {
    WORD.as_ref().map_or_else(Vec::new, |word| {
        word.find_iter(text)
            .map(|found| (found.as_str(), found.end()))
            .collect()
    })
}

fn name_of(word: &str, options: &MentionOptions<'_>) -> Option<String> {
    let name = word.strip_prefix('/')?;
    let listed = options
        .names
        .is_some_and(|names| names.iter().any(|listed| listed == name));
    (regex_test(&NAME_WORD, name) || listed).then(|| name.to_owned())
}

/// `options.stackable?.(command) ?? true`.
fn is_stackable(options: &MentionOptions<'_>, command: &str) -> bool {
    options.stackable.is_none_or(|stackable| stackable(command))
}

/// The names stacked after the first, up to the limit of six skills in all, ending at the first that cannot be.
fn stacked_names(first: &str, following: &[&str], options: &MentionOptions<'_>) -> Vec<String> {
    if options.interactive == Some(false) || !is_stackable(options, first) {
        return Vec::new();
    }
    let mut stacked = Vec::new();
    for word in following.iter().take(MAX_STACKED_SKILLS - 1) {
        let Some(name) = name_of(word, options) else {
            break;
        };
        if !is_stackable(options, &name) {
            break;
        }
        stacked.push(name);
    }
    stacked
}

/// The mentions of the skills at the start of the message: the direct one and the stacked ones.
fn read_leading(message: &str, options: &MentionOptions<'_>) -> Vec<SkillMention> {
    let text = trim_start(message);
    let words = words_of(text);
    let Some(direct) = name_of(words.first().map_or("", |(word, _)| word), options) else {
        return Vec::new();
    };
    let following: Vec<&str> = words.iter().skip(1).map(|(word, _)| *word).collect();
    let stacked = stacked_names(&direct, &following, options);
    let rest = words
        .get(stacked.len())
        .and_then(|(_, end)| text.get(*end..))
        .map_or_else(String::new, |rest| trim(rest).to_owned());
    let mut mentions = vec![SkillMention::Direct {
        command: direct,
        arguments: rest.clone(),
    }];
    mentions.extend(stacked.into_iter().map(|command| SkillMention::Stacked {
        command,
        arguments: rest.clone(),
    }));
    mentions
}

/// The command of a mention.
fn command_of(mention: &SkillMention) -> &str {
    match mention {
        SkillMention::Direct { command, .. }
        | SkillMention::Stacked { command, .. }
        | SkillMention::Named { command } => command,
    }
}

/// The skills a message names: the leading ones, then each other name once.
#[must_use]
pub fn read_skill_mentions(message: &str, options: &MentionOptions<'_>) -> Vec<SkillMention> {
    let mut mentions = read_leading(message, options);
    let mut seen: Vec<String> = mentions
        .iter()
        .map(|mention| command_of(mention).to_owned())
        .collect();
    for (word, _) in words_of(message) {
        let Some(name) = name_of(word, options) else {
            continue;
        };
        if seen.contains(&name) {
            continue;
        }
        seen.push(name.clone());
        mentions.push(SkillMention::Named { command: name });
    }
    mentions
}

crate::registry::exports! {
    "skills/mention" {
        "isLeading" => ok |mention: SkillMention| is_leading(&mention);
    }
}
