//! Loads a plugin from a folder held in memory, the smallest Rust host: it implements the one port
//! a load reads through (`PluginFiles`), calls `loading::load_plugin`, and takes the answer with
//! `ports::now`, since every port of this host answers at once.
//!
//! `cargo run -p agent-plugins --example load_plugin`

#![expect(clippy::print_stdout, reason = "an example prints what it loaded")]

use std::collections::BTreeMap;
use std::future::ready;
use std::sync::Arc;

use agent_plugins::format::load_files::Files;
use agent_plugins::loading::load_plugin::{LoadPluginInput, load_plugin};
use agent_plugins::ports::files::{DirectoryEntry, FileStat, PluginFiles, TextFileReader};
use agent_plugins::ports::{BoxFuture, PortFailure, Signal, now};

/// A plugin folder in memory: each file's path relative to the plugin root, and its text.
struct MemoryFolder(BTreeMap<&'static str, &'static str>);

impl MemoryFolder {
    /// Whether `path` is a folder: `.` (the root) or the folder of some file.
    fn is_folder(&self, path: &str) -> bool {
        path == "."
            || self
                .0
                .keys()
                .any(|file| file.starts_with(&format!("{path}/")))
    }
}

impl TextFileReader for MemoryFolder {
    fn read_text<'a>(
        &'a self,
        path: &'a str,
        _: Option<&'a Signal>,
    ) -> BoxFuture<'a, Result<Option<String>, PortFailure>> {
        Box::pin(ready(Ok(self.0.get(path).map(|text| (*text).to_owned()))))
    }
}

impl PluginFiles for MemoryFolder {
    fn read_bytes<'a>(
        &'a self,
        path: &'a str,
        _: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<u8>>> {
        Box::pin(ready(self.0.get(path).map(|text| text.as_bytes().to_vec())))
    }

    fn list<'a>(
        &'a self,
        path: &'a str,
        _: Option<&'a Signal>,
    ) -> BoxFuture<'a, Option<Vec<DirectoryEntry>>> {
        if !self.is_folder(path) {
            return Box::pin(ready(None));
        }
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        let mut names = BTreeMap::new();
        for file in self.0.keys() {
            if let Some(rest) = file.strip_prefix(&prefix) {
                let (name, is_directory) = rest
                    .split_once('/')
                    .map_or((rest, false), |(head, _)| (head, true));
                names.insert(name.to_owned(), is_directory);
            }
        }
        let entries = names
            .into_iter()
            .map(|(name, is_directory)| DirectoryEntry {
                name,
                is_file: !is_directory,
                is_directory,
            })
            .collect();
        Box::pin(ready(Some(entries)))
    }

    fn stat<'a>(&'a self, path: &'a str, _: Option<&'a Signal>) -> BoxFuture<'a, Option<FileStat>> {
        let stat = if let Some(text) = self.0.get(path) {
            Some(FileStat {
                is_file: true,
                size: text.len() as u64,
                ..FileStat::default()
            })
        } else if self.is_folder(path) {
            Some(FileStat {
                is_directory: true,
                ..FileStat::default()
            })
        } else {
            None
        };
        Box::pin(ready(stat))
    }

    fn exists<'a>(&'a self, path: &'a str, _: Option<&'a Signal>) -> BoxFuture<'a, bool> {
        Box::pin(ready(self.0.contains_key(path) || self.is_folder(path)))
    }
}

fn main() {
    let folder = MemoryFolder(BTreeMap::from([
        (
            ".claude-plugin/plugin.json",
            r#"{"name": "greet", "version": "1.0.0"}"#,
        ),
        (
            "skills/hello/SKILL.md",
            "---\nname: hello\ndescription: Says hello\n---\n\nSay hello to the user.\n",
        ),
    ]));
    let input = LoadPluginInput {
        files: Files(Arc::new(folder)),
        fallback_name: None,
        bundles: None,
        platform: None,
        roots: None,
        entry: None,
        client_version: None,
        local_folder: None,
        signal: None,
    };
    match now(load_plugin(input)) {
        Some(Ok(loaded)) => {
            match &loaded.plugin {
                Some(plugin) => {
                    println!("loaded {}", plugin.name);
                    for skill in &plugin.skills {
                        println!("  skill {}", skill.qualified_name);
                    }
                }
                None => println!("the plugin does not load"),
            }
            for issue in &loaded.issues {
                println!("  {:?} {}: {}", issue.severity, issue.path, issue.message);
            }
        }
        Some(Err(failure)) => println!("a file could not be read: {}", failure.message),
        None => println!("a port did not answer at once"),
    }
}
