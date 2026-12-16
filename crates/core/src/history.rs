use crate::{
    profile::{Output, Workspace},
    repository,
    review::{Action, Change, Kind, LinkChange, Options, Review},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: String,
    pub at: u64,
    pub action: Action,
    pub revision: String,
    pub paths: Vec<PathBuf>,
    #[serde(default)]
    pub links: Vec<LinkChange>,
    pub result: String,
    pub commit: Option<String>,
    pub pushed: bool,
    pub complete: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Backup {
    pub changes: Vec<Change>,
    #[serde(default)]
    pub link_changes: Vec<LinkChange>,
    pub copies: BTreeMap<PathBuf, String>,
    pub outputs: BTreeMap<String, Output>,
}

impl Workspace {
    fn record_path(&self, id: &str, record: &str) -> Result<PathBuf> {
        Uuid::parse_str(id).context("Choose a valid history item.")?;
        checked(&self.profile.data, &format!("history/{id}/{record}.json"))
    }

    pub fn backup(&self, id: &str) -> Result<Backup> {
        json(&self.record_path(id, "backup")?)?.context("This backup is no longer available.")
    }

    pub fn history(&self) -> Result<Vec<Receipt>> {
        let dir = checked(&self.profile.data, "history")?;
        if !dir.is_dir() {
            return Ok(vec![]);
        }
        let mut items = Vec::<Receipt>::new();
        for file in fs::read_dir(dir)?.flatten() {
            let id = file.file_name().to_string_lossy().to_string();
            if Uuid::parse_str(&id).is_ok() {
                if let Some(item) = json(&self.record_path(&id, "receipt")?)? {
                    items.push(item);
                }
            }
        }
        items.sort_by_key(|v| std::cmp::Reverse(v.at));
        Ok(items)
    }

    fn begin(&self, plan: &Review) -> Result<Receipt> {
        let id = Uuid::new_v4().to_string();
        let ledger = &self.state.ledger;
        let backup = Backup {
            changes: plan.changes.clone(),
            link_changes: plan.links.clone(),
            copies: ledger.copies.clone(),
            outputs: ledger.outputs.clone(),
        };
        write_json(&self.record_path(&id, "backup")?, &backup)?;
        let receipt = Receipt {
            id,
            at: now(),
            action: plan.options.action,
            revision: plan.revision.clone(),
            paths: plan.changes.iter().map(|c| c.path.clone()).collect(),
            links: plan.links.clone(),
            result: "Backed up. Check the files before resuming.".into(),
            commit: None,
            pushed: false,
            complete: false,
        };
        self.record(&receipt)?;
        Ok(receipt)
    }

    fn record(&self, receipt: &Receipt) -> Result<()> {
        write_json(&self.record_path(&receipt.id, "receipt")?, receipt)
    }

    fn write_files(&self, plan: &Review) -> Result<()> {
        let mut done = Vec::<&Change>::new();
        let write = (|| {
            for change in &plan.changes {
                if plan.options.action == Action::Update && change.kind == Kind::Source {
                    continue;
                }
                replace(&change.path, &change.before, &change.after)?;
                done.push(change);
            }
            if plan.options.action == Action::Update {
                let revision = plan.branch.as_ref().context("The remote check expired.")?;
                repository::update(&self.state.setup.root, revision, &plan.destinations())?;
            }
            for change in &plan.changes {
                ensure!(
                    read(&change.path)? == change.after,
                    "A file changed during verification."
                );
            }
            for (app, text) in &plan.outputs {
                ensure!(
                    read(&self.agent(app)?.output)?.as_ref() == Some(text),
                    "An app file changed during verification."
                );
            }
            Ok::<(), anyhow::Error>(())
        })();
        if let Err(error) = write {
            let mut failed = false;
            for change in done.into_iter().rev() {
                failed |= replace(&change.path, &change.after, &change.before).is_err();
            }
            ensure!(
                !failed,
                "A file changed during recovery. Open History to compare the saved copies."
            );
            return Err(error);
        }
        Ok(())
    }

    fn accept_changes(
        &mut self,
        plan: &Review,
        receipt: &Receipt,
        incoming: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        let action = plan.options.action;
        let restore = if action == Action::Restore {
            Some(
                self.backup(
                    plan.options
                        .receipt
                        .as_deref()
                        .context("Select a backup.")?,
                )?,
            )
        } else {
            None
        };
        let ledger = &mut self.state.ledger;
        if ledger.last_move.as_ref().is_some_and(|recent| {
            plan.changes
                .iter()
                .any(|change| change.kind == Kind::Source && recent.touches(&change.id))
                || incoming.is_some_and(|files| files.keys().any(|key| recent.touches(key)))
        }) {
            ledger.last_move = None;
        }
        if let Some(files) = incoming {
            for (id, text) in files {
                ledger.incoming_hashes.insert(id.clone(), hash(text));
                ledger.received.insert(id.clone());
                ledger.pending.remove(id);
                if ledger
                    .drafts
                    .get(id)
                    .is_some_and(|draft| draft.text.as_ref() == Some(text))
                {
                    ledger.drafts.remove(id);
                }
            }
        } else if !matches!(action, Action::Restore | Action::Update) {
            ledger.drafts.clear();
            ledger.last_move = None;
            ledger.renames.clear();
            ledger.link_drafts.clear();
        }
        ledger
            .copies
            .retain(|path, _| !plan.retained.iter().any(|folder| within(path, folder)));
        for link in &plan.links {
            if link.after.is_empty() {
                ledger.links.remove(&link.skill);
            } else {
                ledger.links.insert(link.skill.clone(), link.after.clone());
            }
        }
        if let Some(backup) = restore {
            for change in &plan.changes {
                if change.kind == Kind::Skill {
                    if let Some(old) = backup.copies.get(&change.path) {
                        ledger.copies.insert(change.path.clone(), old.clone());
                    } else {
                        ledger.copies.remove(&change.path);
                    }
                }
                if change.kind == Kind::Output {
                    if let Some(old) = backup.outputs.get(&change.id) {
                        ledger.outputs.insert(change.id.clone(), old.clone());
                    } else {
                        ledger.outputs.remove(&change.id);
                    }
                }
            }
        }
        for change in &plan.changes {
            match change.kind {
                Kind::Source if action == Action::Update => {
                    ledger.drafts.remove(&change.id);
                    ledger.pending.remove(&change.id);
                }
                Kind::Source if incoming.is_none() && self.state.setup.external => {
                    ledger
                        .pending
                        .insert(change.id.clone(), change.after.clone());
                }
                Kind::Skill if action != Action::Restore => {
                    if let Some(value) = &change.after {
                        ledger.copies.insert(change.path.clone(), hash(value));
                    } else {
                        ledger.copies.remove(&change.path);
                    }
                }
                _ => {}
            }
        }
        for (app, text) in &plan.outputs {
            let path = self.state.setup.agents[app].output.clone();
            ledger.outputs.insert(
                app.clone(),
                Output {
                    path,
                    text: text.clone(),
                    at: receipt.at,
                    revision: plan.revision.clone(),
                },
            );
        }
        ledger.last_revision = Some(plan.revision.clone());
        self.save()
    }

    pub fn confirm(&mut self, options: Options, token: &str) -> Result<Receipt> {
        self.require_lock()?;
        let plan = self.review(options)?;
        self.commit_review(plan, token, None)
    }

    pub(crate) fn commit_review(
        &mut self,
        plan: Review,
        token: &str,
        incoming: Option<&BTreeMap<String, String>>,
    ) -> Result<Receipt> {
        self.require_lock()?;
        ensure!(
            token == plan.token,
            "Something changed after review. Nothing was written. Review the changes again."
        );
        ensure!(
            plan.can_confirm(),
            "Resolve the highlighted files before applying."
        );
        ensure!(
            !plan.changes.is_empty()
                || !plan.publication.is_empty()
                || !plan.outputs.is_empty()
                || !plan.links.is_empty()
                || !plan.retained.is_empty()
                || incoming.is_some(),
            "Everything is already up to date."
        );
        let mut receipt = self.begin(&plan)?;
        if let Err(err) = self.write_files(&plan) {
            receipt.result = "The change did not finish. Check the backup before retrying.".into();
            self.record(&receipt)?;
            return Err(err);
        }
        if let Some(files) = incoming {
            for (path, text) in files {
                ensure!(
                    self.disk(path)?.as_ref() == Some(text),
                    "An incoming file could not be verified. Check History before retrying."
                );
            }
        }
        self.accept_changes(&plan, &receipt, incoming)?;
        receipt.complete = true;
        receipt.result = match plan.options.action {
            Action::Restore => {
                "Restored the reviewed files. A copy of the replaced version is in History."
            }
            Action::Update => "Updated the local folder and verified the selected files.",
            _ if incoming.is_some() => "Saved the reviewed update and verified the selected files.",
            _ => "Applied locally and verified the selected files.",
        }
        .into();
        self.record(&receipt)?;
        if plan.options.action == Action::Publish {
            let branch = plan.branch.as_ref().context("No reviewed branch.")?;
            match repository::publish(&self.state.setup.root, branch, &plan.destinations()) {
                Ok(result) => {
                    receipt.commit = Some(result.commit.clone());
                    receipt.pushed = result.pushed;
                    if result.pushed {
                        self.state.ledger.published = Some(result.commit);
                        receipt.result = "Published to the private repository. Other computers still need to check in.".into();
                    } else {
                        self.state.ledger.pending_push = Some(result.commit);
                        receipt.result = "Committed locally. Retry the push in Computers when the remote is available.".into();
                    }
                    self.state.ledger.pending.clear();
                    self.save()?;
                }
                Err(error) => {
                    receipt.result = format!("Applied locally. Publication stopped. {error}");
                }
            }
            self.record(&receipt)?;
        }
        Ok(receipt)
    }

    pub fn retry(&mut self, expected: &str) -> Result<()> {
        self.require_lock()?;
        self.writable()?;
        ensure!(
            self.state.setup.git && self.state.ledger.pending_push.as_deref() == Some(expected),
            "Review the local commit first."
        );
        repository::retry_push(&self.state.setup.root, expected)?;
        self.state.ledger.pending_push = None;
        self.state.ledger.published = Some(expected.to_string());
        self.save()?;
        if let Some(mut receipt) = self
            .history()?
            .into_iter()
            .find(|c| c.commit.as_deref() == Some(expected))
        {
            receipt.pushed = true;
            receipt.result =
                "Published the saved commit. Other computers still need to check in.".into();
            self.record(&receipt)?;
        }
        Ok(())
    }
}
