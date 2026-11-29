//! Ported from `src/protocol/mods-ui-names.ts` at sha256:6ab45b17adab, held to its vectors.
//!
//! What the mods reference says about the interface, as data (plugins/mods/reference.md, "Render
//! sites" and "Elements"): the render sites with the fields of `e.props`, what `e.requestId` is and the
//! apps that raise them; the elements with the apps that draw them, the props the VS Code extension
//! ignores, the `Box` border styles and spacing steps, and the `Text` values. Pure data.

use indexmap::IndexMap;
use serde::Serialize;

mod styles;
pub use styles::{
    BORDER_STYLES, BOX_OVERFLOW_X, BUTTON_VARIANTS, FLEX_DIRECTIONS, SpacingStep, TEXT_SIZES,
    TEXT_WEIGHTS, TEXT_WRAPS, spacing_steps,
};

/// The apps that raise a render site.
pub const UI_SURFACES: &[&str] = &["terminal", "desktop", "vscode", "mobile"];

/// The apps of the elements table: its three columns.
pub const ELEMENT_COLUMNS: &[&str] = &["terminal", "desktop", "vscode"];

/// The column of the elements table each app draws by. The table has no column for the mobile app,
/// which the docs name only as an app that raises `Backdrop`; the kit takes it to draw what the
/// Desktop app draws, with the same props, but no `Client` (`drawsElement`; judgment,
/// spec/judgments.md).
#[must_use]
pub fn element_column_of() -> IndexMap<&'static str, &'static str> {
    IndexMap::from([
        ("terminal", "terminal"),
        ("desktop", "desktop"),
        ("vscode", "vscode"),
        ("mobile", "desktop"),
    ])
}

/// What `e.requestId` of a `ui.render` event is.
pub const REQUEST_KINDS: &[&str] = &[
    "pane-id",
    "instance",
    // "The drawn row's id" (2.1.330; before, "the message id").
    "row-id",
    "tool-call-id",
    "agent-id",
    "placed-id",
    "backdrop",
    // "The notice's `text` prefixed with `notice:`": derived from `e.props.text` when the host gives none.
    "notice",
    // `ContextMenu`'s "the menu" (declarations only, Judgment J10.24).
    "menu",
];

/// One render site of the reference's table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderSiteDef {
    /// The fields of `e.props` the table names. A row that describes its props in words ("The
    /// reply's text", "The tool's name, input, and result") names none: the list is then empty
    /// (judgment, spec/judgments.md).
    pub props: Vec<&'static str>,
    /// What `e.requestId` is.
    pub request: &'static str,
    /// The apps that raise it.
    pub surfaces: Vec<&'static str>,
}

fn site(props: &[&'static str], request: &'static str, surfaces: &[&'static str]) -> RenderSiteDef {
    RenderSiteDef {
        props: props.to_vec(),
        request,
        surfaces: surfaces.to_vec(),
    }
}

const ALL: &[&str] = &["terminal", "desktop", "vscode"];
const TERMINAL_AND_DESKTOP: &[&str] = &["terminal", "desktop"];
const TERMINAL: &[&str] = &["terminal"];
/// The Desktop app and the mobile app: the only apps that raise `Backdrop`.
const DESKTOP_AND_MOBILE: &[&str] = &["desktop", "mobile"];

/// The props of the band, each mod's row and the stack of rows alike (reference.md, "Render sites").
const BAND_PROPS: &[&str] = &[
    "hasSurvey",
    "isCollapsed",
    "isWorking",
    "maxRows",
    "bodyColumns",
    "scroll",
    "view",
];

/// `e.requestId` of the `Backdrop` site: one backdrop for each session.
pub const BACKDROP_REQUEST_ID: &str = "backdrop";

/// The render sites of the reference's table, in its order.
#[must_use]
pub fn render_sites() -> IndexMap<&'static str, RenderSiteDef> {
    IndexMap::from([
        (
            "Pane",
            site(
                &[
                    "title",
                    "isFocused",
                    "bodyColumns",
                    "placement",
                    "scroll",
                    "view",
                ],
                "pane-id",
                ALL,
            ),
        ),
        // One mod's row of the band (2.1.323 or later): `e.plugin` names the mod whose row it is.
        (
            "AbovePrompt",
            site(BAND_PROPS, "instance", TERMINAL_AND_DESKTOP),
        ),
        // The stack of the band's rows, `rows` one `{ plugin, tree }` for each, plus the
        // `AbovePrompt` props (2.1.323 or later).
        (
            "AbovePromptList",
            site(
                &[&["rows"], BAND_PROPS].concat(),
                "instance",
                TERMINAL_AND_DESKTOP,
            ),
        ),
        // A row `$.ui.place` put in the transcript: its `requestId` is the one the call returned.
        (
            "Placed",
            site(&["id", "plugin", "onScreen"], "placed-id", TERMINAL),
        ),
        // The session's backdrop (`$.theme.set`): its `requestId` is always `backdrop`.
        (
            "Backdrop",
            site(
                &["scene", "plugin", "glass", "overrideColorScheme"],
                "backdrop",
                DESKTOP_AND_MOBILE,
            ),
        ),
        (
            "UserMessage",
            site(
                &["text", "origin", "isExpanded", "task", "from"],
                "row-id",
                ALL,
            ),
        ),
        ("AssistantMessage", site(&[], "row-id", ALL)),
        ("ToolUse", site(&[], "tool-call-id", ALL)),
        ("ToolResult", site(&[], "tool-call-id", ALL)),
        ("ToolGroup", site(&[], "tool-call-id", ALL)),
        (
            "CommandOutput",
            site(&["command", "text"], "row-id", TERMINAL_AND_DESKTOP),
        ),
        ("AskUserQuestion", site(&[], "tool-call-id", ALL)),
        ("ToolProgress", site(&["kind"], "tool-call-id", TERMINAL)),
        (
            "Spinner",
            site(&["word", "message", "suffix", "mode"], "agent-id", ALL),
        ),
        (
            "TurnDuration",
            site(&["word", "durationMs"], "row-id", TERMINAL),
        ),
        ("InfoNotice", site(&["text", "command"], "notice", TERMINAL)),
        (
            "SessionMode",
            site(&["modes"], "instance", TERMINAL_AND_DESKTOP),
        ),
        (
            "PromptHint",
            site(
                &["isDraft", "isWorking", "hint"],
                "instance",
                TERMINAL_AND_DESKTOP,
            ),
        ),
        // One agent's row in the agent list (2.1.326 or later): the agent's `$.agent.list()`
        // fields, plus those the table names. The terminal, and the VS Code extension's Focus view.
        (
            "AgentRow",
            site(
                &["rowIds", "columns", "body", "isHidden"],
                "agent-id",
                &["terminal", "vscode"],
            ),
        ),
        // The Desktop app's menu on a transcript row; declarations only (Judgment J10.24,
        // `RenderPropsOf.ContextMenu`, claude-code/index.d.ts:13771).
        (
            "ContextMenu",
            site(&["row", "link", "selection", "code"], "menu", &["desktop"]),
        ),
    ])
}

/// The sites, in the order of the reference table.
pub const RENDER_SITE_NAMES: &[&str] = &[
    "Pane",
    "AbovePrompt",
    "AbovePromptList",
    "Placed",
    "Backdrop",
    "UserMessage",
    "AssistantMessage",
    "ToolUse",
    "ToolResult",
    "ToolGroup",
    "CommandOutput",
    "AskUserQuestion",
    "ToolProgress",
    "Spinner",
    "TurnDuration",
    "InfoNotice",
    "SessionMode",
    "PromptHint",
    "AgentRow",
    "ContextMenu",
];

/// The elements of the reference, in its order.
pub const ELEMENT_NAMES: &[&str] = &[
    "Box", "Text", "Button", "Link", "Code", "Markdown", "Input", "Select", "Svg", "Client",
    "Raster", "Image",
    // In the 2.1.330 declarations' per-surface tables, not in the documentation's (Judgment J10.24).
    "Progress", "Shader",
];

/// The apps that draw each element (the check marks of the elements table).
#[must_use]
pub fn element_surfaces() -> IndexMap<&'static str, Vec<&'static str>> {
    let table: [(&str, &[&str]); 14] = [
        ("Box", ALL),
        ("Text", ALL),
        ("Button", ALL),
        ("Link", ALL),
        ("Code", ALL),
        ("Markdown", ALL),
        ("Input", ALL),
        ("Select", ALL),
        ("Svg", &["desktop", "vscode"]),
        ("Client", TERMINAL_AND_DESKTOP),
        ("Raster", TERMINAL),
        ("Image", TERMINAL),
        ("Progress", ALL),
        // The Desktop app; the mobile app takes the Desktop column (claude-code/index.d.ts:4819-4891).
        ("Shader", &["desktop"]),
    ];
    table
        .into_iter()
        .map(|(name, surfaces)| (name, surfaces.to_vec()))
        .collect()
}

/// The elements an app leaves out though its column of the table draws them: the mobile app takes
/// the Desktop column but has no `Client` (the declarations' mobile `Elements` table,
/// claude-code/index.d.ts:4108; Agent Plugins Extended §10.27, Judgment J10.104).
fn not_drawn_by(surface: &str) -> &'static [&'static str] {
    match surface {
        "mobile" => &["Client"],
        _ => &[],
    }
}

/// Whether `surface` draws the element `name`: its column's check mark, less what the app leaves out.
#[must_use]
pub fn draws_element(name: &str, surface: &str) -> bool {
    let column = element_column_of().get(surface).copied();
    let drawn = element_surfaces()
        .get(name)
        .is_some_and(|columns| column.is_some_and(|one| columns.contains(&one)));
    drawn && !not_drawn_by(surface).contains(&name)
}

/// The props the VS Code extension ignores: it draws the element as if they were left out
/// (reference.md, "Elements"). The terminal and the Desktop app ignore none the docs name.
#[must_use]
pub fn vscode_ignored() -> IndexMap<&'static str, Vec<&'static str>> {
    let table: [(&str, &[&str]); 14] = [
        (
            "Box",
            &[
                "position",
                "top",
                "left",
                "right",
                "bottom",
                "alignSelf",
                "borderDimColor",
                "hover",
            ],
        ),
        ("Text", &["size", "mono", "tabular", "hover"]),
        (
            "Button",
            &[
                "hotkey",
                "plain",
                "autoFocus",
                "action",
                "hover",
                "variant",
                "role",
            ],
        ),
        ("Link", &[]),
        ("Code", &["language", "path", "startLine", "format", "wrap"]),
        ("Markdown", &[]),
        ("Input", &["autoFocus", "rows"]),
        ("Select", &["autoFocus"]),
        ("Svg", &["isInteractive"]),
        ("Client", &[]),
        ("Raster", &[]),
        ("Image", &[]),
        ("Progress", &[]),
        ("Shader", &[]),
    ];
    table
        .into_iter()
        .map(|(name, props)| (name, props.to_vec()))
        .collect()
}

/// The `Button` `role` values.
pub const BUTTON_ROLES: &[&str] = &["dismiss"];

crate::registry::exports! {
    "protocol/mods-ui-names" {
        "UI_SURFACES" => ok || UI_SURFACES;
        "ELEMENT_COLUMNS" => ok || ELEMENT_COLUMNS;
        "ELEMENT_COLUMN_OF" => ok element_column_of;
        "REQUEST_KINDS" => ok || REQUEST_KINDS;
        "BACKDROP_REQUEST_ID" => ok || BACKDROP_REQUEST_ID;
        "RENDER_SITES" => ok render_sites;
        "RENDER_SITE_NAMES" => ok || RENDER_SITE_NAMES;
        "ELEMENT_NAMES" => ok || ELEMENT_NAMES;
        "ELEMENT_SURFACES" => ok element_surfaces;
        "drawsElement" => ok |name: String, surface: String| draws_element(&name, &surface);
        "VSCODE_IGNORED" => ok vscode_ignored;
        "BORDER_STYLES" => ok || BORDER_STYLES;
        "SPACING_STEPS" => ok spacing_steps;
        "FLEX_DIRECTIONS" => ok || FLEX_DIRECTIONS;
        "TEXT_WRAPS" => ok || TEXT_WRAPS;
        "BOX_OVERFLOW_X" => ok || BOX_OVERFLOW_X;
        "TEXT_SIZES" => ok || TEXT_SIZES;
        "TEXT_WEIGHTS" => ok || TEXT_WEIGHTS;
        "BUTTON_VARIANTS" => ok || BUTTON_VARIANTS;
        "BUTTON_ROLES" => ok || BUTTON_ROLES;
    }
}
