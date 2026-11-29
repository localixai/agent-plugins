//! Ported from `src/marketplace/marketplace-catalog.ts` at sha256:85cc1f69b302, held to its vectors.
//!
//! Reading a marketplace's catalog once the host has it (plugins/marketplace-reference.md, "Fields by
//! type"): the text of a `url` download or a `file` source, or a `directory` source, "the directory
//! that contains `.claude-plugin/marketplace.json`". Both are `readMarketplace` over the parsed file;
//! invalid JSON or a missing file keeps the marketplace from loading.

use crate::format::issues::error;
use crate::format::marketplace::marketplace::{EntryReader, read_marketplace};
use crate::format::marketplace::types::{MarketplaceContext, MarketplaceResult};
use crate::format::read_json::{JsonRead, invalid_json_syntax, parse_json};
use crate::ports::files::PluginFiles;
use crate::ports::{PortFailure, Signal};

/// Where a marketplace keeps its catalog.
pub const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";

/// The marketplace a `marketplace.json` text holds.
pub fn read_marketplace_text(text: &str, context: &MarketplaceContext) -> MarketplaceResult {
    match parse_json(text) {
        JsonRead::Value { value } => read_marketplace(&value, context, EntryReader::Default),
        JsonRead::Problem { problem, .. } => MarketplaceResult {
            marketplace: None,
            issues: vec![error(MARKETPLACE_FILE, &invalid_json_syntax(&problem))],
        },
    }
}

/// The marketplace of a directory, through `files` rooted at it. A refused read is the port's
/// failure: the package does not catch it.
pub async fn read_marketplace_directory(
    files: &dyn PluginFiles,
    context: &MarketplaceContext,
    signal: Option<&Signal>,
) -> Result<MarketplaceResult, PortFailure> {
    Ok(match files.read_text(MARKETPLACE_FILE, signal).await? {
        None => MarketplaceResult {
            marketplace: None,
            issues: vec![error(MARKETPLACE_FILE, "The marketplace file is missing")],
        },
        Some(text) => read_marketplace_text(&text, context),
    })
}

crate::registry::exports! {
    "marketplace/marketplace-catalog" {
        "MARKETPLACE_FILE" => ok || MARKETPLACE_FILE;
        "readMarketplaceText" => ok |text: String, context: MarketplaceContext| read_marketplace_text(&text, &context);
    }
}
