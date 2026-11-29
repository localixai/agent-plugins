//! Part of the port of `src/protocol/mods-ui-names.ts`: the style tables: borders, spacing, flex,
//! text and buttons.

use indexmap::IndexMap;
use serde::Serialize;

/// `Box` `borderStyle` names; any other value draws no border (reference.md, "`Box` border styles").
pub const BORDER_STYLES: &[&str] = &[
    "single",
    "double",
    "round",
    "bold",
    "singleDouble",
    "doubleSingle",
    "classic",
    "arrow",
    "dashed",
    "quote",
];

/// What one spacing step is, in terminal cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SpacingStep {
    /// Cells across.
    pub across: u32,
    /// Cells down.
    pub down: u32,
}

/// What each spacing step is, in terminal cells (reference.md, "`Box` spacing steps").
#[must_use]
pub fn spacing_steps() -> IndexMap<&'static str, SpacingStep> {
    IndexMap::from([
        ("xs", SpacingStep { across: 1, down: 0 }),
        ("sm", SpacingStep { across: 1, down: 0 }),
        ("md", SpacingStep { across: 2, down: 1 }),
        ("lg", SpacingStep { across: 3, down: 1 }),
        ("xl", SpacingStep { across: 4, down: 2 }),
    ])
}

/// The `Box` `flexDirection` values.
pub const FLEX_DIRECTIONS: &[&str] = &["row", "column", "row-reverse", "column-reverse"];

/// `Text` `wrap` (claude-code/index.d.ts:16833 of 2.1.330: `end`, `middle` and `clip` from 2.1.326).
pub const TEXT_WRAPS: &[&str] = &[
    "wrap",
    "end",
    "middle",
    "truncate",
    "truncate-start",
    "truncate-middle",
    "truncate-end",
    "clip",
];

/// `Box` `overflowX` (claude-code/index.d.ts:1382 of 2.1.330, from 2.1.326).
pub const BOX_OVERFLOW_X: &[&str] = &["visible", "scroll"];

/// The `Text` `size` values.
pub const TEXT_SIZES: &[&str] = &["caption", "footnote", "body", "heading", "title"];

/// The `Text` `weight` values.
pub const TEXT_WEIGHTS: &[&str] = &["regular", "medium", "semibold", "bold"];

/// The `Button` `variant` values.
pub const BUTTON_VARIANTS: &[&str] = &["primary", "secondary"];
