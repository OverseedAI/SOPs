use crate::{
    documents::skill_id,
    profile::Workspace,
    review::{Change, Kind, Review},
    skills::skill_path,
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(crate) const DISABLED: &str = "SKILL.md.disabled";
pub(crate) const ENABLED: &str = "SKILL.md";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum SkillAction {
    Switch {
        id: String,
        enabled: bool,
    },
    Save {
        id: String,
        apps: BTreeSet<String>,
        expected: BTreeSet<String>,
    },
}

pub(crate) fn entry_path(folder: &Path) -> Result<PathBuf> {
    let active = checked(folder, ENABLED)?;
    let disabled = checked(folder, DISABLED)?;
    if disabled.try_exists()? {
        ensure!(
            !active.try_exists()?,
            "This skill has both enabled and disabled files. Check the folder before continuing."
        );
        Ok(disabled)
    } else {
        Ok(active)
    }
}

impl Workspace {
    pub(crate) fn source_path(&self, id: &str) -> Result<PathBuf> {
        let path = checked(&self.state.setup.root, id)?;
        if skill_id(id).is_some_and(|skill| skill_path(skill) == id) {
            return entry_path(path.parent().context("Choose a skill folder.")?);
        }
        Ok(path)
    }

    pub(crate) fn skill_disabled(&self, id: &str) -> Result<bool> {
        validate_name(id)?;
        Ok(self.source_path(&skill_path(id))?.ends_with(DISABLED))
    }
}

impl Review {
    pub(crate) fn switch_skill(&mut self, ws: &Workspace, id: &str, enabled: bool) -> Result<()> {
        validate_name(id)?;
        let key = skill_path(id);
        let ledger = &ws.state.ledger;
        ensure!(
            !ledger.drafts.get(&key).is_some_and(|d| d.text.is_none())
                && !ledger.renames.contains_key(id),
            "Finish removing or renaming this skill first."
        );
        let source = ws.source_path(&key)?;
        self.switch_entry(Kind::Source, &key, source, enabled)?;
        for agent in ws.state.setup.agents.values() {
            let Some(folder) = &agent.skills else {
                continue;
            };
            if ws.has_shared_link(agent, id) {
                continue;
            }
            let root = folder.join(id);
            let assigned = ledger
                .links
                .get(id)
                .is_some_and(|apps| apps.contains(&agent.id));
            let tracked = [ENABLED, DISABLED]
                .iter()
                .any(|name| ledger.copies.contains_key(&root.join(name)));
            if !assigned && !tracked {
                continue;
            }
            let file = entry_path(&root)?;
            let current = read(&file)?;
            ensure!(
                current.is_some_and(|text| ledger.copies.get(&file) == Some(&hash(text))),
                "The {} copy is missing or changed outside SOPs. Check its files first.",
                agent.name
            );
            if file.ends_with(DISABLED) == enabled {
                self.options.targets.insert(agent.id.clone());
                self.switch_entry(Kind::Skill, &agent.id, file, enabled)?;
            }
        }
        Ok(())
    }

    fn switch_entry(&mut self, kind: Kind, id: &str, file: PathBuf, enabled: bool) -> Result<()> {
        let old = if enabled { DISABLED } else { ENABLED };
        let new = if enabled { ENABLED } else { DISABLED };
        ensure!(
            file.ends_with(old),
            "Skill availability changed. Refresh the library."
        );
        let text = read(&file)?.context("Save this skill to the library first.")?;
        let destination = file.with_file_name(new);
        ensure!(
            read(&destination)?.is_none(),
            "Another file is already in this location."
        );
        let change = |path: PathBuf, before, after| Change {
            kind: kind.clone(),
            id: id.to_owned(),
            path,
            before,
            after,
            previous: None,
            needs_approval: false,
        };
        self.changes
            .push(change(destination, None, Some(text.clone())));
        self.changes.push(change(file, Some(text), None));
        Ok(())
    }
}
