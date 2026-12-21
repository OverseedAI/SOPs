use crate::{
    documents::skill_id,
    history::Receipt,
    profile::Workspace,
    rules::RuleHint,
    skill_state::{SkillAction, DISABLED, ENABLED},
    skills::SkillBundle,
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
    Restore,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub action: Action,
    pub targets: BTreeSet<String>,
    pub overwrite: BTreeSet<String>,
    pub receipt: Option<String>,
    pub copies_for: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<SkillAction>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub saved_instructions: bool,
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

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub token: String,
    #[serde(default)]
    pub auto_share: Vec<String>,
    pub options: Options,
    pub changes: Vec<Change>,
    pub links: Vec<LinkChange>,
    #[serde(default)]
    pub shared_links: BTreeMap<String, BTreeSet<String>>,
    pub retained: BTreeSet<PathBuf>,
    pub hints: BTreeMap<String, Vec<RuleHint>>,
    pub blocked: Vec<String>,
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
            path: ws.source_path(id)?,
            before,
            after,
            previous: None,
            needs_approval: false,
        })
    }
}

impl Options {
    fn only_skill(&self) -> Option<&str> {
        match &self.skill {
            Some(SkillAction::Save { id, .. }) => Some(id),
            _ => self.copies_for.as_deref(),
        }
    }
}

impl Review {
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
        let only = self.options.only_skill();
        let desired = ws.proposed_copies(&self.options.targets, only)?;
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
            if only.is_some_and(|id| id != skill) {
                continue;
            }
            if !ws.link_targets(skill).contains(*app)
                && (ws.has_shared_link(ws.agent(app)?, skill)
                    || read(path)?.is_none_or(|text| hash(text) != *recorded))
            {
                self.retained.insert(dir.join(skill));
            }
        }
        let paths = current
            .keys()
            .filter(|path| {
                folders.keys().any(|dir| match only {
                    Some(skill) => path.starts_with(dir.join(skill)),
                    None => within(path, dir),
                })
            })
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

    fn record_copy_selection(&mut self, ws: &Workspace, id: &str) -> Result<()> {
        validate_name(id)?;
        let ledger = &ws.state.ledger;
        ensure!(
            self.options.overwrite.is_empty()
                && self.options.receipt.is_none()
                && !ledger.drafts.keys().any(|path| skill_id(path) == Some(id)),
            "This skill has other edits. Review all changes together."
        );
        let after = ledger
            .link_drafts
            .get(id)
            .context("This selection changed. Check skill availability again.")?;
        let before = ledger.links.get(id).cloned().unwrap_or_default();
        self.options.targets = before.symmetric_difference(after).cloned().collect();
        self.links.push(LinkChange {
            skill: id.into(),
            before,
            after: after.clone(),
        });
        self.record_skills(ws)
    }

    fn record_skill(&mut self, ws: &Workspace, action: SkillAction) -> Result<()> {
        let (id, apps, expected) = match action {
            SkillAction::Switch { id, enabled } => return self.switch_skill(ws, &id, enabled),
            SkillAction::Save { id, apps, expected } => (id, apps, expected),
        };
        validate_name(&id)?;
        ensure!(
            ws.link_targets(&id) == expected,
            "The selected agents changed. Reopen this skill to review them."
        );
        ensure!(
            !ws.state
                .ledger
                .renames
                .iter()
                .any(|(name, old)| *name == id || old.original == id),
            "Review the renamed skill together with its original files."
        );
        let mut view = ws.preview_workspace();
        view.stage_links(&id, apps.clone())?;
        self.options.targets = ws.state.ledger.links.get(&id).cloned().unwrap_or_default();
        self.options.targets.extend(apps);
        self.record_sources(&view)?;
        self.auto_share = crate::cloud::automatic::shared_edits(ws, &self.changes);
        self.record_skills(&view)
    }

    fn record_sources(&mut self, ws: &Workspace) -> Result<()> {
        let ledger = &ws.state.ledger;
        let only = self.options.only_skill();
        for (id, apps) in &ledger.link_drafts {
            if only.is_some_and(|skill| skill != id) {
                continue;
            }
            self.links.push(LinkChange {
                skill: id.clone(),
                before: ledger.links.get(id).cloned().unwrap_or_default(),
                after: apps.clone(),
            });
        }
        for (id, draft) in &ws.state.ledger.drafts {
            if only.is_some() && skill_id(id) != only {
                continue;
            }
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
        let saved_paths: BTreeSet<_> = backup.changes.iter().map(|change| &change.path).collect();
        for old in backup.changes.iter().rev() {
            if old.kind != Kind::Output
                && (old.path.ends_with(ENABLED) || old.path.ends_with(DISABLED))
            {
                let other = old.path.with_file_name(if old.path.ends_with(ENABLED) {
                    DISABLED
                } else {
                    ENABLED
                });
                ensure!(saved_paths.contains(&other) || !other.try_exists()?, "This skill changed between enabled and disabled since the backup. Restore its previous state first.");
            }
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
        let skills = self
            .changes
            .iter()
            .filter(|change| change.kind == Kind::Source)
            .filter_map(|change| skill_id(&change.id))
            .collect::<BTreeSet<_>>();
        for id in skills {
            let apps = ws
                .state
                .setup
                .agents
                .values()
                .filter(|agent| ws.has_shared_link(agent, id))
                .map(|agent| agent.id.clone())
                .collect::<BTreeSet<_>>();
            if !apps.is_empty() {
                self.shared_links.insert(id.into(), apps);
            }
        }
        let mut destinations = BTreeSet::new();
        for c in &self.changes {
            check_path(&c.path)?;
            ensure!(
                destinations.insert(location_key(&c.path)),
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
    pub fn review_install(
        &self,
        bundle: &SkillBundle,
        targets: BTreeSet<String>,
    ) -> Result<Review> {
        let mut view = self.preview_workspace();
        bundle.stage(&mut view)?;
        view.stage_links(bundle.id(), targets.clone())?;
        let mut plan = Review {
            options: Options {
                copies_for: Some(bundle.id().to_owned()),
                targets,
                ..Options::default()
            },
            ..Review::default()
        };
        plan.record_sources(&view)?;
        plan.record_skills(&view)?;
        ensure!(
            plan.changes.iter().all(|change| change.before.is_none()) && plan.retained.is_empty(),
            "This installation would affect existing files. Choose an unused name."
        );
        plan.seal(self)?;
        Ok(plan)
    }

    pub fn install_skill(
        &mut self,
        bundle: &SkillBundle,
        targets: BTreeSet<String>,
        token: &str,
    ) -> Result<Receipt> {
        self.require_lock()?;
        let plan = self.review_install(bundle, targets)?;
        ensure!(
            plan.can_confirm() && token == plan.token,
            "The skill or its destination changed. Review the installation again."
        );
        let result = bundle
            .store_media(self)
            .and_then(|_| self.commit_review(plan, token, None));
        if result.is_err() {
            let _ = self.clean_draft_media();
        }
        result
    }

    pub fn review(&self, options: Options) -> Result<Review> {
        self.plan(options, true)
    }

    pub(crate) fn plan(&self, options: Options, local: bool) -> Result<Review> {
        self.writable()?;
        ensure!(
            !options.saved_instructions
                || (local
                    && options.action == Action::Apply
                    && options.copies_for.is_none()
                    && !options.targets.is_empty()),
            "Choose one or more local apps to apply saved instructions."
        );
        let mut plan = Review {
            options,
            ..Review::default()
        };
        if let Some(skill) = plan.options.skill.clone() {
            ensure!(
                local
                    && plan.options.action == Action::Apply
                    && plan.options.copies_for.is_none()
                    && plan.options.receipt.is_none()
                    && plan.options.overwrite.is_empty()
                    && !plan.options.saved_instructions,
                "Review this skill separately from other changes."
            );
            plan.options.targets.clear();
            if let Err(error) = plan.record_skill(self, skill) {
                plan.blocked.push(error.to_string());
            }
            plan.seal(self)?;
            return Ok(plan);
        }
        match (plan.options.action, plan.options.copies_for.clone()) {
            (Action::Restore, None) => plan.restore(self)?,
            (Action::Apply, Some(id)) if local => {
                if let Err(error) = plan.record_copy_selection(self, &id) {
                    plan.blocked.push(error.to_string());
                }
            }
            (Action::Apply, None) => {
                let drafts = !plan.options.saved_instructions;
                if drafts {
                    plan.record_sources(self)?;
                    if local {
                        plan.auto_share =
                            crate::cloud::automatic::shared_edits(self, &plan.changes);
                    }
                }
                for id in plan.options.targets.clone() {
                    if let Err(error) = plan.record_app(self, &id, drafts) {
                        plan.blocked.push(error.to_string());
                    }
                }
                if drafts {
                    if let Err(error) = plan.record_skills(self) {
                        plan.blocked.push(error.to_string());
                    }
                }
            }
            _ => anyhow::bail!("Review skill copies separately from other changes."),
        }
        plan.seal(self)?;
        Ok(plan)
    }
}
