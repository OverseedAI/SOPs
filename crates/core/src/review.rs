use crate::{
    documents::{valid_source, SourceMap},
    profile::{Workspace, SHARED},
    repository::{self, Revision},
    rules::RuleHint,
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    #[default]
    Apply,
    Publish,
    Update,
    Restore,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub action: Action,
    pub targets: BTreeSet<String>,
    pub overwrite: BTreeSet<String>,
    pub receipt: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Source,
    Output,
    Skill,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: Kind,
    pub id: String,
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
    pub previous: Option<String>,
    pub needs_approval: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LinkChange {
    pub skill: String,
    pub before: BTreeSet<String>,
    pub after: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub token: String,
    pub options: Options,
    pub changes: Vec<Change>,
    pub links: Vec<LinkChange>,
    pub retained: BTreeSet<PathBuf>,
    pub hints: BTreeMap<String, Vec<RuleHint>>,
    pub blocked: Vec<String>,
    pub publication: Vec<Change>,
    pub branch: Option<Revision>,
    pub outputs: BTreeMap<String, String>,
    pub revision: String,
}

impl Change {
    fn source(
        ws: &Workspace,
        id: &str,
        before: Option<String>,
        after: Option<String>,
    ) -> Result<Self> {
        Ok(Self {
            kind: Kind::Source,
            id: id.into(),
            path: checked(&ws.state.setup.root, id)?,
            before,
            after,
            previous: None,
            needs_approval: false,
        })
    }
}

impl Review {
    pub fn destinations(&self) -> SourceMap {
        self.publication
            .iter()
            .map(|c| (c.id.clone(), c.after.clone()))
            .collect()
    }

    pub fn can_confirm(&self) -> bool {
        self.blocked.is_empty() && !self.changes.iter().any(|c| c.needs_approval)
    }

    fn record_app(&mut self, ws: &Workspace, id: &str, drafts: bool) -> Result<()> {
        let agent = ws.agent(id)?;
        ensure!(agent.enabled, "Connect {} first.", agent.name);
        ensure!(
            agent.output.parent().is_some_and(|p| p.is_dir()) || agent.create_dirs,
            "Choose whether SOPs may create the {} folder.",
            agent.name
        );
        let preview = ws.preview(id, &ws.state.setup.host, drafts)?;
        if !preview.hints.is_empty() {
            self.hints.insert(id.to_owned(), preview.hints);
        }
        let output = preview.text;
        ensure!(
            output.len() as u64 <= FILE_LIMIT,
            "The {} instructions exceed 2 MB.",
            agent.name
        );
        let before = read(&agent.output)?;
        let previous = ws
            .state
            .ledger
            .outputs
            .get(id)
            .filter(|prior| same_location(&agent.output, &prior.path))
            .map(|v| v.text.clone());
        let needs_approval = before
            .as_ref()
            .is_some_and(|v| !v.is_empty() && previous.as_ref() != Some(v))
            && !self.options.overwrite.contains(id);
        if before.as_ref() != Some(&output) && !(before.is_none() && output.is_empty()) {
            self.changes.push(Change {
                kind: Kind::Output,
                id: id.into(),
                path: agent.output.clone(),
                before,
                after: Some(output.clone()),
                previous,
                needs_approval,
            });
        }
        if !output.is_empty() || agent.output.exists() {
            self.outputs.insert(id.into(), output);
        }
        Ok(())
    }

    fn record_skills(&mut self, ws: &Workspace) -> Result<()> {
        let mut folders = BTreeMap::new();
        for id in &self.options.targets {
            let agent = ws.agent(id)?;
            ensure!(agent.enabled, "Connect {} first.", agent.name);
            if let Some(dir) = &agent.skills {
                folders.insert(dir, id);
            }
        }
        let desired = ws.proposed_copies(&self.options.targets)?;
        let current = &ws.state.ledger.copies;
        for (path, recorded) in current {
            let Some((dir, app)) = folders.iter().find(|(dir, _)| path.starts_with(dir)) else {
                continue;
            };
            let Some(skill) = path
                .strip_prefix(dir)?
                .iter()
                .next()
                .and_then(|v| v.to_str())
            else {
                continue;
            };
            if !ws.link_targets(skill).contains(*app)
                && read(path)?.is_none_or(|text| hash(text) != *recorded)
            {
                self.retained.insert(dir.join(skill));
            }
        }
        let paths = current
            .keys()
            .filter(|path| folders.keys().any(|dir| within(path, dir)))
            .chain(desired.keys())
            .collect::<BTreeSet<_>>();
        for path in paths {
            if self.retained.iter().any(|dir| within(path, dir)) {
                continue;
            }
            let before = read(path)?;
            let after = desired.get(path).map(|(_, text)| text.clone());
            let modified = before
                .as_ref()
                .is_some_and(|v| current.get(path) != Some(&hash(v)));
            if before == after && (!modified || !current.contains_key(path)) {
                continue;
            }
            ensure!(before == after || !modified,
                "A skill was edited outside SOPs. Compare its files in Skills or unlink the app to keep the local folder.");
            let id = folders
                .iter()
                .find(|(dir, _)| within(path, dir))
                .map(|(_, id)| (*id).clone())
                .context("Choose the app that owns this skill.")?;
            self.changes.push(Change {
                kind: Kind::Skill,
                id,
                path: path.clone(),
                before,
                after,
                previous: None,
                needs_approval: false,
            });
        }
        Ok(())
    }

    fn record_sources(&mut self, ws: &Workspace) -> Result<()> {
        let ledger = &ws.state.ledger;
        for (id, apps) in &ledger.link_drafts {
            self.links.push(LinkChange {
                skill: id.clone(),
                before: ledger.links.get(id).cloned().unwrap_or_default(),
                after: apps.clone(),
            });
        }
        for (id, draft) in &ws.state.ledger.drafts {
            let doc = ws.document(id)?;
            if doc.conflict {
                self.blocked.push(format!(
                    "{id} was edited elsewhere. Compare both versions before applying."
                ));
            }
            if doc.disk != draft.text {
                self.changes
                    .push(Change::source(ws, id, doc.disk, draft.text.clone())?);
            }
        }
        Ok(())
    }

    fn record_publication(&mut self, ws: &Workspace, branch: &Revision) -> Result<()> {
        ensure!(
            ws.state.ledger.pending_push.is_none(),
            "Retry the saved commit in Computers first."
        );
        ensure!(
            branch.head == branch.upstream,
            "The remote branch changed. Check for updates before publishing."
        );
        let root = &ws.state.setup.root;
        let mut approved = ws.state.ledger.pending.clone();
        for (id, text) in &approved {
            ensure!(
                ws.disk(id)? == *text,
                "{id} changed since you applied it. Review that source first."
            );
        }
        for change in self.changes.iter().filter(|c| c.kind == Kind::Source) {
            approved.insert(change.id.clone(), change.after.clone());
        }
        ensure!(
            branch.changed.iter().all(|id| approved.contains_key(id)),
            "The folder has unrelated changes. Resolve them outside SOPs before publishing."
        );
        for (id, after) in approved {
            ensure!(
                valid_source(&id),
                "Only reviewed source files can be published."
            );
            if let Some(value) = &after {
                ws.ensure_shareable(&id, value)?;
            }
            let before = repository::read_at(root, &branch.head, &id)?;
            if before != after {
                self.publication
                    .push(Change::source(ws, &id, before, after)?);
            }
        }
        ensure!(
            !self.publication.is_empty(),
            "There are no source changes to publish."
        );
        Ok(())
    }

    fn incoming(&mut self, ws: &mut Workspace, branch: &Revision) -> Result<()> {
        ensure!(
            branch.changed.is_empty() && ws.state.ledger.pending_push.is_none(),
            "Resolve local repository changes before updating."
        );
        ensure!(
            !branch.incoming.is_empty() || branch.head == branch.upstream,
            "A local commit needs to be pushed first."
        );
        for id in &branch.incoming {
            ensure!(valid_source(id), "The remote includes files outside managed instructions and skills. Review them in Git.");
            let before = ws.disk(id)?;
            let after = repository::read_at(&ws.state.setup.root, &branch.upstream, id)?;
            ensure!(
                id != SHARED || after.is_some(),
                "The remote removed the shared document. Review the folder first."
            );
            let mut change = Change::source(ws, id, before.clone(), after.clone())?;
            if let Some(draft) = ws.state.ledger.drafts.get(id) {
                if draft.text != after {
                    change.previous = draft.text.clone();
                    self.blocked.push(format!("Your private draft of {id} overlaps this update. Keep a copy or resolve it before continuing."));
                }
            }
            ws.revise(id, after, before)?;
            self.publication.push(change.clone());
            self.changes.push(change);
        }
        Ok(())
    }

    fn restore(&mut self, ws: &Workspace) -> Result<()> {
        let id = self
            .options
            .receipt
            .as_deref()
            .context("Choose a backup from History.")?;
        let backup = ws.backup(id)?;
        for link in &backup.link_changes {
            ensure!(
                !ws.state.ledger.link_drafts.contains_key(&link.skill),
                "Review the pending changes to {} before restoring.",
                link.skill
            );
            let current = ws.link_targets(&link.skill);
            if current == link.before {
                continue;
            }
            ensure!(
                current == link.after,
                "The apps using {} have changed since this backup.",
                link.skill
            );
            ensure!(
                link.before.iter().all(|id| ws.agent(id).is_ok()),
                "A previously linked app is no longer available."
            );
            self.links.push(LinkChange {
                skill: link.skill.clone(),
                before: current,
                after: link.before.clone(),
            });
        }
        for old in backup.changes.iter().rev() {
            let current = read(&old.path)?;
            if current == old.before {
                continue;
            }
            ensure!(
                current == old.after,
                "A file has changed since this backup. Compare the saved copy in History first."
            );
            if old.kind == Kind::Source {
                ensure!(
                    !ws.state.ledger.drafts.contains_key(&old.id),
                    "Save or move the overlapping draft before restoring."
                );
            }
            let mut inverse = old.clone();
            inverse.before = current;
            inverse.after = old.before.clone();
            inverse.needs_approval = false;
            self.changes.push(inverse);
        }
        ensure!(
            !self.changes.is_empty() || !self.links.is_empty(),
            "These files already match the backup."
        );
        Ok(())
    }

    fn seal(&mut self, ws: &Workspace) -> Result<()> {
        for (i, c) in self.changes.iter().enumerate() {
            check_path(&c.path)?;
            ensure!(
                !self.changes[..i]
                    .iter()
                    .any(|other| same_location(&other.path, &c.path)),
                "Two changes would write to the same path."
            );
            if c.path.metadata().is_ok_and(|m| m.permissions().readonly()) {
                self.blocked.push(format!("{} is read-only.", c.id));
            }
        }
        self.revision = fingerprint(&(
            &self.outputs,
            &self.links,
            &self
                .changes
                .iter()
                .filter(|v| v.kind == Kind::Source)
                .map(|v| (&v.id, &v.after))
                .collect::<Vec<_>>(),
        ))?;
        self.token = fingerprint(&(&self, &ws.state))?;
        Ok(())
    }
}

impl Workspace {
    pub fn review(&mut self, options: Options) -> Result<Review> {
        self.writable()?;
        let mut plan = Review {
            options,
            changes: vec![],
            links: vec![],
            retained: BTreeSet::new(),
            hints: BTreeMap::new(),
            publication: vec![],
            branch: None,
            blocked: vec![],
            outputs: BTreeMap::new(),
            revision: String::new(),
            token: String::new(),
        };
        let action = plan.options.action;
        if action == Action::Restore {
            plan.restore(self)?;
        } else {
            let original = self.state.ledger.clone();
            let result = (|| {
                if matches!(action, Action::Update | Action::Publish) {
                    ensure!(self.state.setup.git, "Connect a trusted Git folder first.");
                    let branch = repository::inspect(&self.state.setup.root, true)?;
                    if action == Action::Update {
                        self.state
                            .ledger
                            .drafts
                            .retain(|id, _| branch.incoming.contains(id));
                        self.state.ledger.link_drafts.clear();
                        plan.incoming(self, &branch)?;
                    }
                    plan.branch = Some(branch);
                }
                if action != Action::Update {
                    plan.record_sources(self)?;
                }
                for id in plan.options.targets.clone() {
                    if let Err(error) = plan.record_app(self, &id, true) {
                        plan.blocked.push(error.to_string());
                    }
                }
                if let Err(error) = plan.record_skills(self) {
                    plan.blocked.push(error.to_string());
                }
                if action == Action::Publish {
                    let branch = plan
                        .branch
                        .clone()
                        .context("Select a private repository.")?;
                    plan.record_publication(self, &branch)?;
                }
                Ok::<(), anyhow::Error>(())
            })();
            self.state.ledger = original;
            result?;
        }
        plan.seal(self)?;
        Ok(plan)
    }
}
