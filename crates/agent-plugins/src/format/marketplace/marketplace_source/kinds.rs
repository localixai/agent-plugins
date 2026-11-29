//! Part of the port of `src/format/marketplace/marketplace-source.ts`: the schema and the builder
//! of each source kind.

use super::{
    Built, Fields, HEADER_MAP, MarketplaceSourceOptions, TEXT, built, git_fields, path_or_default,
    repo_built,
};
use crate::format::marketplace::types::MarketplaceSource;
use crate::zod::{self, Schema, Shape, fields};
use std::sync::LazyLock;

pub(super) static URL: LazyLock<Schema> = LazyLock::new(|| {
    zod::object(fields! {
        "url" => TEXT.clone(),
        "headers" => HEADER_MAP.optional(),
        "headersHelper" => TEXT.optional(),
    })
});
pub(super) static GITHUB: LazyLock<Schema> =
    LazyLock::new(|| zod::object(fields! { "repo" => TEXT.clone(), ..git_fields() }));
pub(super) static GIT: LazyLock<Schema> =
    LazyLock::new(|| zod::object(fields! { "url" => TEXT.clone(), ..git_fields() }));
// `version` and `registry` are the SDK's shape of an npm source, not the docs' table (spec/judgments.md).
pub(super) static NPM: LazyLock<Schema> = LazyLock::new(|| {
    zod::object(fields! {
        "package" => TEXT.clone(),
        "version" => TEXT.optional(),
        "registry" => TEXT.optional(),
    })
});
pub(super) static PATH: LazyLock<Schema> =
    LazyLock::new(|| zod::object(fields! { "path" => TEXT.clone() }));
pub(super) static NONE: LazyLock<Schema> = LazyLock::new(|| zod::object(Shape::new()));
pub(super) static HOST_PATTERN: LazyLock<Schema> =
    LazyLock::new(|| zod::object(fields! { "hostPattern" => TEXT.clone() }));
pub(super) static PATH_PATTERN: LazyLock<Schema> =
    LazyLock::new(|| zod::object(fields! { "pathPattern" => TEXT.clone() }));

pub(super) fn url_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::Url {
        url: fields.url.unwrap_or_default(),
        headers: fields.headers,
        headers_helper: fields.headers_helper,
    })
}

pub(super) fn github_built(fields: Fields, options: &MarketplaceSourceOptions) -> Built {
    let repo = fields.repo.unwrap_or_default();
    let checked = repo_built(&repo, options.policy);
    Built {
        source: Some(MarketplaceSource::Github {
            repo,
            reference: fields.reference,
            path: path_or_default(fields.path),
            sparse_paths: fields.sparse_paths,
            skip_lfs: fields.skip_lfs,
        }),
        ..checked
    }
}

pub(super) fn git_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::Git {
        url: fields.url.unwrap_or_default(),
        reference: fields.reference,
        path: path_or_default(fields.path),
        sparse_paths: fields.sparse_paths,
        skip_lfs: fields.skip_lfs,
    })
}

pub(super) fn npm_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::Npm {
        package: fields.package.unwrap_or_default(),
        version: fields.version,
        registry: fields.registry,
    })
}

pub(super) fn file_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::File {
        path: fields.path.unwrap_or_default(),
    })
}

pub(super) fn directory_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::Directory {
        path: fields.path.unwrap_or_default(),
    })
}

pub(super) fn skills_dir_built(_: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::SkillsDir {})
}

pub(super) fn host_pattern_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::HostPattern {
        host_pattern: fields.host_pattern.unwrap_or_default(),
    })
}

pub(super) fn path_pattern_built(fields: Fields, _: &MarketplaceSourceOptions) -> Built {
    built(MarketplaceSource::PathPattern {
        path_pattern: fields.path_pattern.unwrap_or_default(),
    })
}
