//! Part of the port of `src/marketplace/dependencies.ts`: a dependency's issues and the check of an
//! installed copy.

use super::{InstalledDependency, PATH, dependency_id};
use crate::format::issues::{PluginIssue, error};
use crate::marketplace::semver::satisfies_range;
use crate::marketplace::types::NormalizedDependency;
use serde::{Deserialize, Serialize};

/// The `errorDetails.type` `claude plugin list --json` carries for a dependency problem
/// (plugins/troubleshooting.md, "Dependency errors"): `dependency-unsatisfied` for a dependency that
/// is not installed (also with the `@synced` note) or disabled, `dependency-version-unsatisfied` for
/// `Requires "<dep>" <range>, installed <version>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyErrorType {
    /// `dependency-unsatisfied`.
    DependencyUnsatisfied,
    /// `dependency-version-unsatisfied`.
    DependencyVersionUnsatisfied,
}

/// What is wrong with the dependency: no copy meets it, its copy is off, or its version is
/// outside the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyCause {
    /// `missing`.
    Missing,
    /// `disabled`.
    Disabled,
    /// `out-of-range`.
    OutOfRange,
}

/// A dependency problem, with the type the host reports it under and the facts a host words its
/// own advice from. Judgment (spec/judgments.md): `message` is the documented text; Claude Code
/// 2.1.322 adds `` — run `claude plugin install <dep>`, or check that its marketplace is added ``
/// to the `is not installed` line, advice for its own CLI, which the kit leaves to the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyIssue {
    /// The issue itself.
    #[serde(flatten)]
    pub issue: PluginIssue,
    /// The type the host reports it under.
    pub error_type: DependencyErrorType,
    /// The declared dependency: `name@marketplace`, or `name` when it names no marketplace.
    pub dependency: String,
    /// What is wrong.
    pub cause: DependencyCause,
}

pub(super) const fn cause_type(cause: DependencyCause) -> DependencyErrorType {
    match cause {
        DependencyCause::Missing | DependencyCause::Disabled => {
            DependencyErrorType::DependencyUnsatisfied
        }
        DependencyCause::OutOfRange => DependencyErrorType::DependencyVersionUnsatisfied,
    }
}

pub(super) fn issue_for(
    dep: &NormalizedDependency,
    cause: DependencyCause,
    message: &str,
) -> DependencyIssue {
    let dependency = dependency_id(dep);
    DependencyIssue {
        issue: error(&format!("{PATH}.{dependency}"), message),
        error_type: cause_type(cause),
        dependency,
        cause,
    }
}

/// The version a copy states, as the troubleshooting message shows it.
pub(super) fn shown(version: Option<&str>) -> &str {
    version.unwrap_or("(no version)")
}

/// The range check of one copy: no range, or a local copy, passes; no version satisfies no range.
pub(super) fn range_issue(
    dep: &NormalizedDependency,
    copy: &InstalledDependency,
) -> Option<DependencyIssue> {
    let range = dep.range.as_deref()?;
    if copy.local == Some(true) {
        return None;
    }
    if copy
        .version
        .as_deref()
        .is_some_and(|version| satisfies_range(version, range))
    {
        return None;
    }
    Some(issue_for(
        dep,
        DependencyCause::OutOfRange,
        &format!(
            "Requires \"{}\" {range}, installed {}",
            dependency_id(dep),
            shown(copy.version.as_deref())
        ),
    ))
}

/// Whether a declared dependency is met by its installed copy (plugins/troubleshooting.md,
/// "Dependency errors"): `Dependency "<dep>" is not installed`, `... is disabled`, and
/// `Requires "<dep>" <range>, installed <version>`. A `--plugin-dir` copy meets the entry whatever
/// its version. The dependency is named as the entry declares it, a disabled `--plugin-dir` copy
/// too: not `<name>@inline` (spec J16.24, oracle 2.1.325).
#[must_use]
pub fn check_installed_dependency(
    dep: &NormalizedDependency,
    installed: Option<&InstalledDependency>,
) -> Option<DependencyIssue> {
    let Some(installed) = installed else {
        let message = format!("Dependency \"{}\" is not installed", dependency_id(dep));
        return Some(issue_for(dep, DependencyCause::Missing, &message));
    };
    if !installed.enabled {
        let message = format!(
            "Dependency \"{}\" is disabled — enable it or remove the dependency",
            dependency_id(dep)
        );
        return Some(issue_for(dep, DependencyCause::Disabled, &message));
    }
    range_issue(dep, installed)
}
