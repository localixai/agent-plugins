//! The rows of `src/settings/key-spec.ts` as the package exports them (`KEY_SPECS`, `SPECS`), for
//! the conformance exports: each row's data without its functions.

use indexmap::IndexMap;
use serde::Serialize;

use super::{KEY_SPECS, RepairKind, ScopeRule};
use crate::settings::general::exceptions::ManagedException;
use crate::settings::general::rows::GENERAL_SPECS;
use crate::settings::merge::MergeKind;
use crate::settings::value_spec::ValueSpec;

/// A row as the package holds it: its data, without the functions the crate calls (`combine`,
/// `pinnedWhen`, `read`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SpecRow {
    scopes: ScopeRule,
    merge: MergeRow,
    #[serde(skip_serializing_if = "Option::is_none")]
    repair: Option<RepairKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exception: Option<&'static ManagedException>,
    #[serde(skip_serializing_if = "Option::is_none")]
    admin: Option<AdminRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<&'static [&'static str]>,
}

#[derive(Serialize)]
struct MergeRow {
    kind: MergeKind,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    blocks_parent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owns: Option<bool>,
}

fn row_of(spec: &'static ValueSpec, repair: Option<RepairKind>) -> SpecRow {
    SpecRow {
        scopes: spec.scopes,
        merge: MergeRow {
            kind: spec.merge.kind,
        },
        repair,
        exception: spec.exception.map(|rule| &**rule),
        admin: spec.admin.as_ref().map(|admin| AdminRow {
            blocks_parent: admin.blocks_parent,
            owns: admin.owns,
        }),
        path: spec.path,
    }
}

pub(super) fn key_spec_rows() -> IndexMap<&'static str, SpecRow> {
    KEY_SPECS
        .iter()
        .map(|(key, row)| (*key, row_of(&row.spec, Some(row.repair))))
        .collect()
}

pub(super) fn spec_rows() -> IndexMap<&'static str, SpecRow> {
    let general = GENERAL_SPECS
        .iter()
        .map(|(key, row)| (*key, row_of(row, None)));
    key_spec_rows().into_iter().chain(general).collect()
}
