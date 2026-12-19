use crate::{
    documents::likely_sensitive,
    profile::Workspace,
    storage::{fingerprint, json, write_json},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

const TITLE_LIMIT: usize = 120;
const TEXT_LIMIT: usize = 128 * 1024;
const LIBRARY_LIMIT: usize = 8 * 1024 * 1024;
const PROMPT_LIMIT: usize = 2_000;
const STALE: &str =
    "Your prompts changed in another window. Reopen Prompts to see the latest version.";

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub id: String,
    pub title: String,
    pub text: String,
    pub pinned: bool,
    pub trashed: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromptEdit {
    pub id: Option<String>,
    pub title: String,
    pub text: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromptLibrary {
    pub items: Vec<Prompt>,
    pub draft: Option<PromptEdit>,
}

#[derive(Serialize)]
pub struct PromptSnapshot {
    pub version: String,
    #[serde(flatten)]
    pub library: PromptLibrary,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum PromptChange {
    Checkpoint { edit: Option<PromptEdit> },
    Save { edit: PromptEdit },
    Pin { id: String, pinned: bool },
    Trash { id: String },
    Restore { id: String },
    Delete { id: String },
}

#[derive(Serialize)]
pub struct PromptMatch<'a> {
    pub id: &'a str,
    pub title: &'a str,
}

fn validate(title: &str, text: &str, complete: bool) -> Result<()> {
    ensure!(
        title.chars().count() <= TITLE_LIMIT && !title.chars().any(char::is_control),
        "Use a single line of up to {TITLE_LIMIT} characters for the title."
    );
    ensure!(
        text.len() <= TEXT_LIMIT && !text.contains('\0'),
        "Keep the prompt under 128 KB and use plain text."
    );
    ensure!(
        !complete || !title.trim().is_empty() && !text.trim().is_empty(),
        "Enter a title and prompt before saving."
    );
    Ok(())
}

impl PromptSnapshot {
    pub fn compose(&self, version: &str, id: &str, details: &str) -> Result<String> {
        ensure!(self.version == version, "{STALE}");
        let item = self.library.find(id)?;
        ensure!(!item.trashed, "Restore this prompt to use it.");
        if details.trim().is_empty() {
            Ok(item.text.clone())
        } else {
            Ok(format!("{}\n\n{details}", item.text))
        }
    }
}

impl PromptLibrary {
    fn check_saved(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for item in &self.items {
            validate(&item.title, &item.text, true)?;
            ensure!(
                Uuid::try_parse(&item.id).is_ok() && ids.insert(&item.id),
                "The prompt library has an invalid or repeated prompt ID. Your file is unchanged."
            );
        }
        if let Some(edit) = &self.draft {
            validate(&edit.title, &edit.text, false)?;
            if let Some(id) = &edit.id {
                ensure!(
                    !self.find(id)?.trashed,
                    "A pending edit refers to a prompt in Trash."
                );
            }
        }
        Ok(())
    }

    fn snapshot(self) -> Result<PromptSnapshot> {
        Ok(PromptSnapshot {
            version: fingerprint(&self)?,
            library: self,
        })
    }

    pub fn find(&self, id: &str) -> Result<&Prompt> {
        self.items.iter().find(|p| p.id == id).context(STALE)
    }

    pub fn search(&self, query: &str) -> Vec<&Prompt> {
        let query = query.trim().to_lowercase();
        if query.len() > 2048 {
            return Vec::new();
        }
        self.items
            .iter()
            .filter(|p| !p.trashed)
            .filter(|p| {
                query.is_empty()
                    || p.title.to_lowercase().contains(&query)
                    || p.text.to_lowercase().contains(&query)
            })
            .filter(|p| !likely_sensitive(&p.title) && !likely_sensitive(&p.text))
            .collect()
    }

    pub fn matches(&self, query: &str) -> Vec<PromptMatch<'_>> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        self.search(query)
            .into_iter()
            .take(80)
            .map(|p| PromptMatch {
                id: &p.id,
                title: &p.title,
            })
            .collect()
    }

    fn active(&mut self, id: &str) -> Result<&mut Prompt> {
        self.items
            .iter_mut()
            .find(|p| p.id == id && !p.trashed)
            .context(STALE)
    }

    fn update(&mut self, change: PromptChange) -> Result<()> {
        use PromptChange::*;
        match change {
            Checkpoint { edit } => {
                if let Some(entry) = &edit {
                    validate(&entry.title, &entry.text, false)?;
                    if let Some(id) = &entry.id {
                        self.active(id)?;
                    }
                }
                self.draft = edit;
            }
            Save { edit } => {
                validate(&edit.title, &edit.text, true)?;
                ensure!(
                    self.draft.as_ref().is_none_or(|draft| draft.id == edit.id),
                    "Finish your open prompt in SOPs first."
                );
                let title = edit.title.trim().to_owned();
                if let Some(id) = edit.id {
                    let item = self.active(&id)?;
                    item.title = title;
                    item.text = edit.text;
                } else {
                    ensure!(
                        self.items.len() < PROMPT_LIMIT,
                        "Remove unused prompts from Trash first."
                    );
                    self.items.insert(
                        0,
                        Prompt {
                            id: Uuid::new_v4().to_string(),
                            title,
                            text: edit.text,
                            pinned: false,
                            trashed: false,
                        },
                    );
                }
                self.draft = None;
            }
            Pin { id, pinned } => self.active(&id)?.pinned = pinned,
            Trash { id } => {
                ensure!(
                    self.draft.as_ref().and_then(|d| d.id.as_ref()) != Some(&id),
                    "Finish editing this prompt before moving it to Trash."
                );
                self.active(&id)?.trashed = true;
            }
            Restore { id } => {
                let item = self
                    .items
                    .iter_mut()
                    .find(|p| p.id == id && p.trashed)
                    .context(STALE)?;
                item.trashed = false;
            }
            Delete { id } => {
                ensure!(self.find(&id)?.trashed, "Move this prompt to Trash first.");
                self.items.retain(|p| p.id != id);
            }
        }
        Ok(())
    }
}

impl Workspace {
    pub fn prompts(&self) -> Result<PromptSnapshot> {
        let library: PromptLibrary =
            json(&self.profile.data.join("prompts.json"))?.unwrap_or_default();
        library.check_saved()?;
        library.snapshot()
    }

    pub fn change_prompt(&self, version: &str, change: PromptChange) -> Result<PromptSnapshot> {
        self.require_lock()?;
        let mut snapshot = self.prompts()?;
        ensure!(snapshot.version == version, "{STALE}");
        snapshot.library.update(change)?;
        let next = snapshot.library.snapshot()?;
        ensure!(
            serde_json::to_vec(&next.library)?.len() <= LIBRARY_LIMIT,
            "The prompt library is full. Delete unused items in Trash to make room."
        );
        write_json(&self.profile.data.join("prompts.json"), &next.library)?;
        Ok(next)
    }
}
