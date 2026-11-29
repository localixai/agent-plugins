//! Ported from `src/hooks/env-file/files.ts` at sha256:e5dcb31654c4, held to its vectors.
//!
//! What a command hook asks for its `CLAUDE_ENV_FILE`: the path for this event and this hook's shell,
//! or none. `shell` is `undefined` for a hook in exec form, which runs no shell.

use std::sync::Arc;

use indexmap::IndexMap;
use serde::Deserialize;

use super::events::{env_file_cleared_by, env_file_kind_of, shell_has_env_file};
use super::ports::{EnvFileKind, EnvFileStore};
use super::powershell_reader::{
    PowershellReadOptions, PowershellVariables, read_powershell_variables,
};
use crate::js::promise_all;
use crate::ports::command_runner::ShellKind;
use crate::ports::{BoxFuture, Signal};

/// What `powershellVariables` takes.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct PowershellOptions {
    /// A Windows host.
    pub windows: bool,
    /// A sandboxed PowerShell command receives none of the variables.
    pub sandboxed: bool,
}

/// What `createEnvFiles` takes.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvFilesOptions {
    /// The session the files are of: every call to the store names it.
    pub session_id: String,
    /// The script `CLAUDE_ENV_FILE` named in the launch environment ("any script you set `CLAUDE_ENV_FILE`
    /// to before launch"). Judgment (spec/judgments.md): it is a third source that a shell runs first;
    /// the hooks of the session never write it, they get the session's own files.
    #[serde(default)]
    pub launch_script: Option<String>,
}

/// The files of one session: what hooks write them, and what the shells that run later read from them.
pub struct EnvFiles {
    store: Arc<dyn EnvFileStore>,
    session_id: String,
    launch_script: Option<String>,
}

/// The files of one session over the host's store.
#[must_use]
pub fn create_env_files(store: Arc<dyn EnvFileStore>, options: EnvFilesOptions) -> EnvFiles {
    EnvFiles {
        store,
        session_id: options.session_id,
        launch_script: options.launch_script,
    }
}

impl EnvFiles {
    /// The path for this event and this hook's shell, or none.
    pub async fn path_for(
        &self,
        event: &str,
        shell: Option<ShellKind>,
        signal: &Signal,
    ) -> Option<String> {
        let kind = env_file_kind_of(event);
        match kind {
            Some(kind) if shell_has_env_file(shell) => {
                Some(self.store.path(&self.session_id, kind, signal).await)
            }
            _ => None,
        }
    }

    /// Run before an event's hooks: a `CwdChanged` clears what `CwdChanged` and `FileChanged` hooks wrote.
    pub async fn before_event(&self, event: &str, signal: &Signal) {
        let kind = env_file_cleared_by(event);
        if let Some(kind) = kind {
            self.store.clear(&self.session_id, kind, signal).await;
        }
    }

    /// The scripts a Bash command runs before itself, in order: a script `CLAUDE_ENV_FILE` named at
    /// launch, the file of `SessionStart` and `Setup`, the file of `CwdChanged` and `FileChanged`
    /// ("Each Bash command runs the file's contents as shell code before the command itself").
    pub async fn scripts(&self, signal: &Signal) -> Vec<String> {
        let mut scripts: Vec<String> = self.launch_script.iter().cloned().collect();
        scripts.push(
            self.store
                .path(&self.session_id, EnvFileKind::Session, signal)
                .await,
        );
        scripts.push(
            self.store
                .path(&self.session_id, EnvFileKind::Cwd, signal)
                .await,
        );
        scripts
    }

    /// The variables a PowerShell command receives (`readPowershellVariables` over every script).
    pub async fn powershell_variables(
        &self,
        options: PowershellOptions,
        signal: &Signal,
    ) -> PowershellVariables {
        if options.sandboxed {
            return PowershellVariables {
                variables: IndexMap::new(),
                issues: Vec::new(),
            };
        }
        let paths = self.scripts(signal).await;
        let reads: Vec<BoxFuture<'_, Option<String>>> = paths
            .iter()
            .map(|path| self.store.read(path, signal))
            .collect();
        let texts = promise_all(reads).await;
        let joined = texts.into_iter().flatten().collect::<Vec<_>>().join("\n");
        read_powershell_variables(
            &joined,
            PowershellReadOptions {
                windows: options.windows,
            },
        )
    }
}

/// What a command hook asks of the session's files (`HookEnvFiles`): the path for its event and
/// shell, or none.
pub trait HookEnvFiles: Send + Sync {
    /// The path for this event and this hook's shell, or none.
    fn path_for<'a>(
        &'a self,
        event: &'a str,
        shell: Option<ShellKind>,
        signal: &'a Signal,
    ) -> BoxFuture<'a, Option<String>>;
}

impl HookEnvFiles for EnvFiles {
    fn path_for<'a>(
        &'a self,
        event: &'a str,
        shell: Option<ShellKind>,
        signal: &'a Signal,
    ) -> BoxFuture<'a, Option<String>> {
        Box::pin(Self::path_for(self, event, shell, signal))
    }
}
