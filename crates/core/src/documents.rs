use crate::{
    media::is_media,
    profile::{Agent, Draft, DraftMove, Workspace, POLICY, SHARED},
    rules::{compare, RuleHint},
    storage::*,
};
use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub text: String,
    pub base: Option<String>,
    pub disk: Option<String>,
    pub draft: bool,
    pub conflict: bool,
    pub deleted: bool,
    pub binary: bool,
    pub version: String,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub id: String,
    pub text: Option<String>,
    pub version: String,
    #[serde(default)]
    pub resolve: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Section {
    pub source: String,
    pub text: String,
    pub apps: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct Preview {
    pub sections: Vec<Section>,
    pub hints: Vec<RuleHint>,
    pub text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    #[serde(flatten)]
    pub agent: Agent,
    pub installed: bool,
    pub exists: bool,
    pub managed: bool,
    pub verified: bool,
    pub at: Option<u64>,
    pub revision: Option<String>,
    pub problem: Option<String>,
}

pub fn skill_id(path: &str) -> Option<&str> {
    let (name, rest) = path.strip_prefix("shared/skills/")?.split_once('/')?;
    (!rest.is_empty() && safe_name(name)).then_some(name)
}

pub fn valid_source(id: &str) -> bool {
    if validate_relative(id).is_err() {
        return false;
    }
    match id.split('/').collect::<Vec<_>>().as_slice() {
        ["shared", "core.md"]
        | ["shared", "coding-memory", "instructions.md"]
        | ["agents", _, "extra.md"] => true,
        ["hosts", _, file] => file.strip_suffix(".md").is_some_and(safe_name),
        ["shared", "skills", _, ..] => skill_id(id).is_some() && supported_asset(id),
        _ => false,
    }
}

pub fn supported_asset(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    !matches!(
        name,
        "credentials.json" | "auth.json" | "secrets.json" | "id_rsa" | "id_ed25519"
    ) && !name.starts_with("secrets.")
        && !name.ends_with(".env")
        && (is_media(Path::new(path))
            || matches!(
                name.rsplit('.').next().unwrap_or_default(),
                "md" | "txt"
                    | "markdown"
                    | "toml"
                    | "rs"
                    | "json"
                    | "yaml"
                    | "yml"
                    | "css"
                    | "html"
                    | "js"
                    | "py"
                    | "sh"
                    | "ts"
                    | "csv"
                    | "xml"
                    | "svg"
                    | "sql"
                    | "rb"
                    | "ps1"
                    | "mjs"
                    | "jsx"
                    | "tsx"
                    | "go"
                    | "lua"
                    | "ini"
                    | "zsh"
                    | "fish"
                    | "bash"
                    | "license"
            ))
}

pub fn likely_sensitive(text: &str) -> bool {
    use std::sync::LazyLock;
    static SENSITIVE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r#"(?im)(-----BEGIN [^\n]*PRIVATE KEY-----|(?:SOPS1-[a-zA-Z0-9_-]{32,}|sk-[a-zA-Z0-9_-]{12,}|gh[pousr]_[a-zA-Z0-9]{15,}|github_pat_[a-zA-Z0-9_]{15,}|AKIA[A-Z0-9]{16}|xox[baprs]-[a-zA-Z0-9-]{10,})|[a-z]+://[^/\s:@]+:[^/@\s]+@|(?:password|passwd|private[_-]?key|api[_-]?key|authorization|bearer|secret|token)["']?\s*(?:[=:]\s*|\s+)["']?(?:Bearer )?[a-zA-Z0-9+/._=-]{7,})"#
    ).expect("valid credential pattern")
    });
    SENSITIVE.is_match(text)
}

pub fn source_ids(agent: &str, host: &str, policy: bool) -> Vec<String> {
    if policy && agent == "opencode" {
        return vec![POLICY.into()];
    }
    let mut ids = vec![SHARED.into()];
    if policy && matches!(agent, "claude" | "codex" | "pi" | "antigravity") {
        ids.push(POLICY.into());
    }
    ids.extend([
        format!("agents/{agent}/extra.md"),
        format!("hosts/{host}/host.md"),
        format!("hosts/{host}/{agent}.md"),
    ]);
    ids
}

impl Workspace {
    pub fn disk(&self, id: &str) -> Result<Option<String>> {
        ensure!(
            valid_source(id),
            "Choose a supported instruction or skill file."
        );
        read(&checked(&self.state.setup.root, id)?)
    }

    pub fn content(&self, id: &str) -> Result<Option<String>> {
        if let Some(draft) = self.state.ledger.drafts.get(id) {
            Ok(draft.text.clone())
        } else {
            self.disk(id)
        }
    }

    pub fn document(&self, id: &str) -> Result<Document> {
        let disk = self.disk(id)?;
        let draft = self.state.ledger.drafts.get(id);
        let version = fingerprint(&(&self.profile.data, id, &disk, draft))?;
        let (text, base) = if let Some(draft) = draft {
            (draft.text.clone(), draft.base.clone())
        } else {
            (disk.clone(), disk.clone())
        };
        Ok(Document {
            id: id.to_owned(),
            binary: is_media(Path::new(id)),
            deleted: draft.is_some() && text.is_none(),
            conflict: draft.is_some() && disk != base && text != disk,
            text: text.unwrap_or_default(),
            base,
            disk,
            draft: draft.is_some(),
            version,
        })
    }

    pub fn revise(&mut self, id: &str, text: Option<String>, base: Option<String>) -> Result<()> {
        ensure!(valid_source(id), "This file is outside your setup.");
        ensure!(
            id != SHARED || text.is_some(),
            "The shared document must stay in the setup."
        );
        if let Some(value) = &text {
            ensure!(
                value.len() as u64 <= FILE_LIMIT && !value.contains('\0'),
                "Use a text file under 2 MB."
            );
            ensure!(
                !value.starts_with("<!-- GENERATED by 'agents apply'")
                    && !value.starts_with("<!-- Generated by SOPs"),
                "Copy just the instructions, without the generated header."
            );
        }
        if self
            .state
            .ledger
            .last_move
            .as_ref()
            .is_some_and(|change| change.touches(id))
        {
            self.state.ledger.last_move = None;
        }
        if text == base {
            self.state.ledger.drafts.remove(id);
        } else {
            self.state
                .ledger
                .drafts
                .insert(id.to_string(), Draft { base, text });
        }
        Ok(())
    }

    pub fn edit(&mut self, edits: &[Edit]) -> Result<Vec<Document>> {
        self.writable()?;
        let mut visited = BTreeSet::new();
        for edit in edits {
            let current = self.document(&edit.id)?;
            ensure!(
                !current.binary || edit.text.is_none(),
                "Bundled assets are read-only. Import a folder to add media."
            );
            ensure!(visited.insert(&edit.id), "A document was selected twice.");
            ensure!(
                edit.version == current.version,
                "This document changed in another editor. Compare both versions before saving."
            );
            ensure!(
                !current.conflict || edit.resolve,
                "Compare your draft with the changed file before saving."
            );
            self.revise(&edit.id, edit.text.clone(), current.disk)?;
        }
        self.save()?;
        edits.iter().map(|edit| self.document(&edit.id)).collect()
    }

    pub fn move_passage(
        &mut self,
        from: &str,
        version: &str,
        to: &str,
        start: usize,
        passage: &str,
    ) -> Result<()> {
        self.writable()?;
        ensure!(
            from != to
                && !passage.trim().is_empty()
                && skill_id(from).is_none()
                && skill_id(to).is_none()
                && to != POLICY,
            "Select instructions and a different destination."
        );
        let mut origin = self.document(from)?;
        let mut destination = self.document(to)?;
        ensure!(
            version == origin.version
                && origin
                    .text
                    .get(start..)
                    .is_some_and(|rest| rest.starts_with(passage)),
            "The selected text changed. Select it again."
        );
        ensure!(
            !origin.conflict && !destination.conflict,
            "Compare the changed document before moving this text."
        );
        ensure!(
            !destination.text.contains(passage.trim()),
            "This passage is already in the destination."
        );
        let before = self
            .state
            .ledger
            .drafts
            .iter()
            .filter(|(id, _)| *id == from || *id == to)
            .map(|(id, draft)| (id.clone(), draft.clone()))
            .collect();
        origin.text.replace_range(start..start + passage.len(), "");
        let newline = if destination.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if !destination.text.is_empty() && !destination.text.ends_with('\n') {
            destination.text.push_str(newline);
        }
        destination.text.push_str(passage);
        if !destination.text.ends_with('\n') {
            destination.text.push_str(newline);
        }
        self.revise(to, Some(destination.text), destination.disk)?;
        let keep = from == SHARED || origin.disk.is_some() || !origin.text.is_empty();
        self.revise(from, keep.then_some(origin.text), origin.disk)?;
        self.state.ledger.last_move = Some(DraftMove {
            id: uuid::Uuid::new_v4().to_string(),
            from: from.to_owned(),
            to: to.to_owned(),
            before,
            versions: [self.document(from)?.version, self.document(to)?.version],
        });
        self.save()
    }

    pub fn undoable_move(&self) -> Option<&DraftMove> {
        let change = self.state.ledger.last_move.as_ref()?;
        let versions = [
            self.document(&change.from).ok()?.version,
            self.document(&change.to).ok()?.version,
        ];
        (change.versions == versions).then_some(change)
    }

    pub fn undo_move(&mut self, id: &str) -> Result<()> {
        self.writable()?;
        ensure!(
            self.undoable_move().is_some_and(|change| change.id == id),
            "One of the files changed. Review the current drafts first."
        );
        let ledger = &mut self.state.ledger;
        if let Some(change) = ledger.last_move.take() {
            ledger.drafts.remove(&change.from);
            ledger.drafts.remove(&change.to);
            ledger.drafts.extend(change.before);
        }
        self.save()
    }

    pub fn discard(&mut self, id: &str, version: &str) -> Result<()> {
        ensure!(
            !self
                .undoable_move()
                .is_some_and(|change| change.touches(id)),
            "Undo the move to restore both documents together."
        );
        ensure!(
            self.document(id)?.version == version,
            "The draft changed. Check the latest version first."
        );
        self.state.ledger.drafts.remove(id);
        self.save()
    }

    pub fn preview(&self, agent: &str, host: &str, drafts: bool) -> Result<Preview> {
        self.agent(agent)?;
        validate_name(host)?;
        let setup = &self.state.setup;
        let get = |id: &str| {
            if drafts {
                self.content(id)
            } else {
                self.disk(id)
            }
        };
        let policy = get(POLICY)?.is_some();
        let mut apps_by_source = BTreeMap::<String, Vec<String>>::new();
        for id in setup.agents.keys() {
            for source in source_ids(id, host, policy) {
                apps_by_source.entry(source).or_default().push(id.clone());
            }
        }
        let mut sections = Vec::new();
        let mut text = if setup.external {
            format!("<!-- GENERATED by 'agents apply' from {} — edit the repo, not this file. layers: shared/core.md + agents/{agent}/extra.md + hosts/{host}/{{host.md,{agent}.md}} -->\n\n", setup.root.display())
        } else {
            String::new()
        };
        for source in source_ids(agent, host, policy) {
            let value = get(&source)?.unwrap_or_default();
            if !value.is_empty() || source == SHARED || source == POLICY {
                if !sections.is_empty() {
                    if setup.external {
                        text.push('\n');
                    } else if !text.is_empty() {
                        text.push_str(if text.ends_with('\n') { "\n" } else { "\n\n" });
                    }
                }
                text.push_str(&value);
            }
            sections.push(Section {
                apps: apps_by_source.remove(&source).unwrap_or_default(),
                source,
                text: value,
            });
        }
        let hints = if drafts { compare(&sections) } else { vec![] };
        Ok(Preview {
            sections,
            text,
            hints,
        })
    }

    pub fn status(&self, agent: &Agent) -> AppStatus {
        let output = self
            .state
            .ledger
            .outputs
            .get(&agent.id)
            .filter(|o| same_location(&o.path, &agent.output));
        let current = read(&agent.output);
        let verified =
            output.is_some_and(|o| current.as_ref().ok().and_then(|v| v.as_ref()) == Some(&o.text));
        AppStatus {
            agent: agent.clone(),
            installed: agent.output.parent().is_some_and(|p| p.is_dir()),
            exists: agent.output.exists(),
            managed: output.is_some(),
            verified,
            at: output.map(|o| o.at),
            revision: output.map(|o| o.revision.clone()),
            problem: current.err().map(|e| e.to_string()),
        }
    }

    pub fn ensure_shareable(&self, id: &str, text: &str) -> Result<()> {
        if likely_sensitive(text) {
            bail!("{id} may contain a credential. Remove it before sharing.");
        }
        ensure!(
            !self.state.ledger.received.contains(id),
            "A received document cannot be forwarded to a different computer."
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SearchHit {
    pub id: String,
    pub line: usize,
    pub text: String,
}
