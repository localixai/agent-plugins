//! Ported from `src/hooks/output/stage.ts` at sha256:875857240add, held to its vectors.
//!
//! The real output stage the engine takes: parse, cap, merge (hooks.md, "JSON output"), over the
//! host's scratch port. `OutputStage` is the stage's shape (`OutputStage` of
//! `src/hooks/verdict/types.ts`): a host may pass its own (`HookEngineOptions.output`).

use std::fmt;
use std::sync::Arc;

use super::limit::{LimitRequest, LimitedOutputs, limit_outputs};
use super::merge::{TaggedOutput, merge_outputs};
use super::parse::{ParseResult, parse_hook_output};
use crate::hooks::verdict::types::MergedOutput;
use crate::js::{JsObject, JsValue};
use crate::ports::scratch_files::ScratchFiles;
use crate::ports::{BoxFuture, Signal};

/// The options of `createOutputStage`.
#[derive(Clone, Default)]
pub struct OutputStageOptions {
    /// Where text over the 10,000-character cap is saved; without it such text is cut at the cap.
    pub scratch: Option<Arc<dyn ScratchFiles>>,
}

/// `OutputStage`: what the verdict and the dispatch lean on.
pub trait OutputStage: Send + Sync {
    /// `parse(event, json)`: one hook's JSON output read for the event.
    ///
    /// # Errors
    ///
    /// The event is not one the stage reads.
    fn parse(&self, event: &str, json: &JsValue) -> Result<ParseResult, String>;
    /// Spills or cuts each hook's text over the cap; runs before `merge`.
    fn limit<'a>(
        &'a self,
        event: &'a str,
        outputs: Vec<JsObject>,
        signal: Signal,
    ) -> BoxFuture<'a, LimitedOutputs>;
    /// `facts` are the event's own, for the rules that depend on them (`policy_settings`, the
    /// tool's name).
    fn merge(&self, event: &str, outputs: Vec<TaggedOutput>, facts: &JsValue) -> MergedOutput;
}

/// The real stage (`createOutputStage`): `parseHookOutput`, `limitOutputs` over its scratch port,
/// `mergeOutputs`.
#[derive(Clone)]
pub struct CoreOutputStage {
    scratch: Option<Arc<dyn ScratchFiles>>,
}

impl fmt::Debug for CoreOutputStage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CoreOutputStage")
    }
}

impl OutputStage for CoreOutputStage {
    fn parse(&self, event: &str, json: &JsValue) -> Result<ParseResult, String> {
        parse_hook_output(event, json)
    }

    fn limit<'a>(
        &'a self,
        event: &'a str,
        outputs: Vec<JsObject>,
        signal: Signal,
    ) -> BoxFuture<'a, LimitedOutputs> {
        Box::pin(async move {
            let request = LimitRequest {
                signal,
                scratch: self.scratch.clone(),
            };
            limit_outputs(event, outputs, &request).await
        })
    }

    fn merge(&self, event: &str, outputs: Vec<TaggedOutput>, facts: &JsValue) -> MergedOutput {
        merge_outputs(event, outputs, facts)
    }
}

/// The real output stage the engine takes: parse, cap, merge (hooks.md, "JSON output").
#[must_use]
pub fn create_output_stage(options: OutputStageOptions) -> CoreOutputStage {
    CoreOutputStage {
        scratch: options.scratch,
    }
}
