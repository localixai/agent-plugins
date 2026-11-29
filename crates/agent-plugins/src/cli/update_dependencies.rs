//! Ported from `src/cli/update-dependencies.ts` at sha256:1b46b26bccb1, held to its vectors.
//!
//! The dependencies `claude plugin update` installs (spec §16.24.1 item 4, §17.7): a declared
//! dependency the plugin is missing is installed under the limits of an install, except while
//! `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` is set; the ones left unmet are listed after `still
//! unresolved:`, with why none was installed when traffic is off (§16.30). The opening of that line
//! and the `(+ N dependencies: …)` list are the kit's (spec/judgments.md).

use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

use crate::marketplace::dependency_graph::GraphFacts;
use crate::marketplace::dependency_install_plan::{InstallRequest, InstallStep, install_closure};
use crate::marketplace::install_scopes::InstallScope;
use crate::ports::environment::Environment;
use crate::updates::env_flags::{DISABLE_NONESSENTIAL_TRAFFIC, is_set};

/// " (+ N dependencies: <ids>)" over the steps' ids.
fn listed<'a>(ids: impl ExactSizeIterator<Item = &'a str>) -> String {
    let count = ids.len();
    if count == 0 {
        return String::new();
    }
    format!(
        " (+ {count} dependencies: {})",
        ids.collect::<Vec<_>>().join(", ")
    )
}

/// "The success message lists them": ` (+ N dependencies: <ids>)` (wording: spec/judgments.md).
#[must_use]
pub fn dependency_list(steps: &[InstallStep]) -> String {
    listed(steps.iter().map(|step| step.id.as_str()))
}

const NO_TRAFFIC_LINE: &str =
    "Dependencies are not installed while non-essential traffic is turned off.";

/// What an update does about the plugin's dependencies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum UpdateDependencies {
    /// The catalog plugins to fetch before planning again (as `InstallPlan.needs`).
    Needs {
        /// Their ids.
        needs: Vec<String>,
    },
    /// What to install, and the lines added after the success line.
    Planned {
        /// The dependencies to install with the update; empty when none is.
        steps: Vec<InstallStep>,
        /// The lines added after the success line.
        lines: Vec<String>,
    },
}

const fn nothing() -> UpdateDependencies {
    UpdateDependencies::Planned {
        steps: Vec::new(),
        lines: Vec::new(),
    }
}

fn id_of_issue(path: &str) -> &str {
    path.strip_prefix("dependencies.").unwrap_or(path)
}

fn unresolved_line(ids: &[String]) -> Vec<String> {
    if ids.is_empty() {
        return Vec::new();
    }
    let unique: IndexSet<&String> = ids.iter().collect();
    let joined: Vec<&str> = unique.into_iter().map(String::as_str).collect();
    vec![format!(
        "Dependencies still unresolved: {}",
        joined.join(", ")
    )]
}

/// The plugin an update targets.
#[derive(Clone, Debug, Deserialize)]
pub struct UpdateTarget {
    /// `name@marketplace`.
    pub id: String,
    /// Its scope.
    pub scope: InstallScope,
}

/// The dependencies of `id` the update installs (only the core's `update_plan` calls it), or names as unresolved; nothing without `graph`.
///
/// # Errors
///
/// What the closure throws.
pub fn update_dependencies(
    target: &UpdateTarget,
    graph: Option<&GraphFacts>,
    env: &dyn Environment,
) -> Result<UpdateDependencies, String> {
    let Some(graph) = graph.filter(|graph| graph.catalog.contains_key(&target.id)) else {
        return Ok(nothing());
    };
    let closure = install_closure(
        &InstallRequest {
            root: target.id.clone(),
            scope: target.scope,
            operation: "update".to_owned(),
            host_version: None,
        },
        graph,
    )?;
    let left: Vec<String> = closure.left_out.iter().map(|one| one.id.clone()).collect();
    if is_set(env, DISABLE_NONESSENTIAL_TRAFFIC) {
        let mut unmet: Vec<String> = closure.steps.iter().map(|step| step.id.clone()).collect();
        unmet.extend(left);
        if unmet.is_empty() {
            return Ok(nothing());
        }
        let mut lines = unresolved_line(&unmet);
        lines.push(NO_TRAFFIC_LINE.to_owned());
        return Ok(UpdateDependencies::Planned {
            steps: Vec::new(),
            lines,
        });
    }
    if !closure.needs.is_empty() {
        return Ok(UpdateDependencies::Needs {
            needs: closure.needs,
        });
    }
    let mut unmet: Vec<String> = closure
        .issues
        .iter()
        .map(|issue| id_of_issue(&issue.path).to_owned())
        .collect();
    unmet.extend(left);
    Ok(UpdateDependencies::Planned {
        steps: closure.steps,
        lines: unresolved_line(&unmet),
    })
}

crate::registry::exports! {
    "cli/update-dependencies" {
        "dependencyList" => ok |steps: Vec<InstallStep>| dependency_list(&steps);
    }
}
