use crate::{
    documents::likely_sensitive,
    profile::{Workspace, POLICY, SHARED},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, env, path::Path};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub at: u64,
    pub name: String,
    pub apps: BTreeMap<String, BTreeMap<String, String>>,
}

fn native_memory(home: &Path, app: &str) -> Option<bool> {
    let config = |file: &str| read(&home.join(file)).ok().flatten();
    match app {
        "claude" => serde_json::from_str::<Value>(&config(".claude/settings.json")?)
            .ok()?
            .get("autoMemoryEnabled")?
            .as_bool(),
        "codex" => toml::from_str::<toml::Value>(&config(".codex/config.toml")?)
            .ok()?
            .get("features")?
            .get("memories")?
            .as_bool(),
        "antigravity" => {
            let settings =
                serde_json::from_str::<Value>(&config(".gemini/config/config.json")?).ok()?;
            let user = settings
                .get("userSettings")
                .or_else(|| settings.get("user_settings"))?;
            user.get("nativeMemoryEnabled")
                .or_else(|| user.get("native_memory_enabled"))?
                .as_bool()
        }
        _ => None,
    }
}

fn installed(name: &str) -> bool {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    env::var_os("PATH")
        .is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(&file).is_file()))
}

impl Workspace {
    pub fn inspect_computer(&self) -> Result<Snapshot> {
        let mut apps = BTreeMap::new();
        let policy = self.disk(POLICY)?.is_some();
        for agent in self.state.setup.agents.values() {
            let id = agent.id.as_str();
            let memory = match id {
                "hermes" => "Personal assistant · excluded",
                "codex" | "claude" | "antigravity" => match native_memory(&self.profile.home, id) {
                    Some(false) => "Off in app settings",
                    Some(true) => "On in app settings",
                    None => "Native setting unknown",
                },
                "pi" | "opencode" if policy => "Instructions only",
                _ => "Unverified",
            };
            let status = self.status(agent);
            let state = if status.problem.is_some() {
                "Cannot read file"
            } else if status.verified {
                "Matches last applied file"
            } else if status.managed {
                "Changed outside SOPs"
            } else if status.exists {
                "Personal file"
            } else {
                "Unknown"
            };
            apps.insert(
                agent.name.clone(),
                BTreeMap::from([
                    ("Instructions".to_string(), state.into()),
                    ("Memory".to_string(), memory.into()),
                    (
                        "Management".to_string(),
                        if agent.enabled { "Connected" } else { "Off" }.into(),
                    ),
                    ("Credentials".to_string(), "Redacted".into()),
                ]),
            );
        }
        Ok(Snapshot {
            at: now(),
            name: self.state.setup.name.clone(),
            apps,
        })
    }

    pub fn diagnostics(&self, capture: bool) -> Result<Value> {
        let current = self.inspect_computer()?;
        let setup = &self.state.setup;
        let file = checked(&self.profile.data, "snapshots.json")?;
        let mut snapshots: Vec<Snapshot> = json(&file)?.unwrap_or_default();
        if capture {
            self.require_lock()?;
            snapshots.insert(0, current.clone());
            snapshots.truncate(24);
            write_json(&file, &snapshots)?;
        }
        let age_dir = self.profile.home.join(".config/sops/age");
        let encryption =
            setup.root.join(".sops.yaml").exists() || setup.root.join("secrets").is_dir();
        let prerequisite = age_dir.join("keys.txt").is_file();
        Ok(json!({
            "current": current, "snapshots": snapshots, "encryption": encryption,
            "hasKeyFile": prerequisite, "hasSops": installed("sops"), "hasGit": installed("git"),
            "hasCli": installed("sopsctl"), "data": self.profile.data, "version": env!("CARGO_PKG_VERSION")
        }))
    }

    pub fn export_document(&self, path: &Path, text: &str) -> Result<()> {
        ensure!(
            path.extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("md")),
            "Save as a Markdown file."
        );
        ensure!(
            text.len() as u64 <= FILE_LIMIT && !likely_sensitive(text),
            "This document is too large or may contain a credential. Check it before exporting."
        );
        ensure!(
            !path.starts_with(&self.profile.data)
                && !path.starts_with(&self.state.setup.root)
                && !self
                    .state
                    .setup
                    .agents
                    .values()
                    .any(|a| same_location(&a.output, path)),
            "Choose a new file outside your setup."
        );
        atomic(path, text.as_bytes(), true)
    }

    pub fn export_template(&self, directory: &Path) -> Result<()> {
        let text = self
            .disk(SHARED)?
            .context("Apply shared instructions first.")?;
        self.ensure_shareable(SHARED, &text)?;
        let folder = directory.join("SOPs template");
        check_path(&folder)?;
        ensure!(
            !folder.exists()
                && !folder.starts_with(&self.state.setup.root)
                && !folder.starts_with(&self.profile.data),
            "Choose a folder without an existing SOPs template."
        );
        let path = checked(&folder, SHARED)?;
        atomic(&path, text.as_bytes(), true)?;
        ensure!(
            read(&path)?.as_ref() == Some(&text),
            "The exported template could not be verified."
        );
        Ok(())
    }
}
