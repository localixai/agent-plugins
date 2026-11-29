//! Part of the port of `src/marketplace/fetch-plan.ts`: the plan for each source kind but a
//! command.

use super::{ARCHIVE_LIMITS, Planned, planned, refused};
use crate::marketplace::source_safety::{
    NpmPackageSource, NpmSafety, archive_url_issues, github_repo_issues, npm_package_issues,
    npm_registry_issues, npm_spec_of, read_git_address, ref_issues, repository_path_issues,
};
use crate::marketplace::types::{
    ArchiveFetchPlan, Checkout, FetchPlan, FetchPlanContext, GitFetchPlan, NpmFetchPlan, RootDepth,
};
use crate::ports::marketplace::GitRepository;
use indexmap::IndexMap;

pub(super) const fn checkout_of(reference: Option<&String>, sha: Option<&String>) -> Checkout {
    if sha.is_some() {
        return Checkout::Sha;
    }
    if reference.is_none() {
        Checkout::DefaultBranch
    } else {
        Checkout::Ref
    }
}

/// A source's `ref` and `sha`.
pub(super) struct Pin<'a> {
    pub(super) reference: Option<&'a String>,
    pub(super) sha: Option<&'a String>,
}

/// `ref` and `sha`: "When you set both, Claude Code checks out `sha`".
pub(super) fn pinned(pin: &Pin<'_>, repo: GitRepository) -> GitFetchPlan {
    GitFetchPlan {
        repo,
        reference: pin.reference.cloned(),
        sha: pin.sha.cloned(),
        checkout: checkout_of(pin.reference, pin.sha),
        subdir: None,
        sparse: false,
        partial_clone: false,
        lfs: "pointer-files".to_owned(),
    }
}

pub(super) fn plan_github(repo: &str, pin: &Pin<'_>) -> Planned {
    let mut issues = github_repo_issues(repo, "source.repo");
    issues.extend(ref_issues(pin.reference.map(String::as_str), "source.ref"));
    if !issues.is_empty() {
        return refused(issues);
    }
    let shorthand = GitRepository::Shorthand {
        shorthand: repo.to_owned(),
    };
    planned(FetchPlan::Git(pinned(pin, shorthand)))
}

pub(super) fn plan_url(url: &str, pin: &Pin<'_>) -> Planned {
    let reading = read_git_address(url, false, "source.url");
    let mut issues = reading.issues;
    issues.extend(ref_issues(pin.reference.map(String::as_str), "source.ref"));
    match reading.repo {
        Some(repo) if issues.is_empty() => planned(FetchPlan::Git(pinned(pin, repo))),
        _ => refused(issues),
    }
}

/// "Claude Code checks out only that subdirectory", with a partial clone over `https` or SSH.
pub(super) fn plan_git_subdir(url: &str, path: &str, pin: &Pin<'_>) -> Planned {
    let reading = read_git_address(url, true, "source.url");
    let mut issues = reading.issues;
    issues.extend(repository_path_issues(path, "source.path"));
    issues.extend(ref_issues(pin.reference.map(String::as_str), "source.ref"));
    match reading.repo {
        Some(repo) if issues.is_empty() => planned(FetchPlan::Git(GitFetchPlan {
            subdir: Some(path.to_owned()),
            sparse: true,
            partial_clone: reading.partial_clone,
            ..pinned(pin, repo)
        })),
        _ => refused(issues),
    }
}

/// An `npm` source's fields.
pub(super) struct NpmSource<'a> {
    pub(super) package: &'a str,
    pub(super) version: Option<&'a String>,
    pub(super) registry: Option<&'a String>,
}

pub(super) fn plan_npm(source: &NpmSource<'_>, context: &FetchPlanContext) -> Planned {
    let safety = NpmSafety {
        default_registry: context.default_npm_registry.clone(),
    };
    let package = NpmPackageSource {
        package: source.package.to_owned(),
        version: source.version.cloned(),
    };
    let mut issues = npm_package_issues(&package, &safety, "source");
    if let Some(registry) = source.registry {
        issues.extend(npm_registry_issues(registry, &safety, "source.registry"));
    }
    if !issues.is_empty() {
        return refused(issues);
    }
    planned(FetchPlan::Npm(NpmFetchPlan {
        spec: npm_spec_of(source.package, source.version.map(String::as_str)),
        registry: source.registry.cloned(),
        run_install_scripts: false,
        install_dependencies: false,
    }))
}

pub(super) fn plan_archive(url: &str, sha256: Option<&String>) -> Planned {
    let issues = archive_url_issues(url, "source.url");
    if !issues.is_empty() {
        return refused(issues);
    }
    planned(FetchPlan::Archive(ArchiveFetchPlan {
        url: url.to_owned(),
        sha256: sha256.map(|sha256| sha256.to_lowercase()),
        limits: ARCHIVE_LIMITS,
        // Entry and source headers are merged by the download-headers step; none are known here.
        headers: IndexMap::new(),
        root_depth: RootDepth::TopOrOneDown,
    }))
}
