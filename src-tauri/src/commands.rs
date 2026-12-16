use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sops_core::{
    documents::Edit,
    pairing::{self, Hub},
    profile::{device_name, hosts, platform_name, Agent, Profile, POLICY},
    repository,
    review::Options,
    search::SearchFilter,
};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, RwLock},
};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[derive(Clone)]
pub struct Desktop(Arc<RwLock<ActiveSetup>>);

struct ActiveSetup {
    profile: Profile,
    hub: Hub,
}

impl ActiveSetup {
    fn new(profile: Profile) -> Self {
        let hub = Hub::new(profile.clone());
        Self { profile, hub }
    }
}

impl Desktop {
    pub fn new(profile: Profile) -> Self {
        Self(Arc::new(RwLock::new(ActiveSetup::new(profile))))
    }

    pub fn resume(&self) -> Result<()> {
        self.0
            .read()
            .map_err(|_| anyhow::anyhow!("Reopen SOPs to resume sharing."))?
            .hub
            .resume()
    }

    pub fn execute(&self, app: &AppHandle, request: Operation) -> Result<Value> {
        let unavailable = |_| anyhow::anyhow!("Reopen SOPs to use this setup.");
        if let Operation::Start {
            root,
            name,
            host,
            confirmation,
            switch_from,
        } = request
        {
            let mut session = self
                .0
                .write()
                .map_err(|_| anyhow::anyhow!("Reopen SOPs before changing setups."))?;
            let profile = &session.profile;
            let workspace = if let Some(current) = switch_from {
                ensure!(
                    profile.inspect_state()?.state.setup.root == current,
                    "Review the current setup before switching."
                );
                profile.switch(
                    root.as_deref(),
                    &name,
                    host.as_deref(),
                    confirmation
                        .as_deref()
                        .context("Review this setup first.")?,
                )?
            } else {
                profile.start(
                    root.as_deref(),
                    &name,
                    host.as_deref(),
                    confirmation.as_deref(),
                )?
            };
            if workspace.profile.data != session.profile.data {
                let _ = session.hub.cancel();
                *session = ActiveSetup::new(workspace.profile.clone());
                let hub = session.hub.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = hub.resume();
                });
            }
            drop(workspace);
            return session.summary();
        }
        let session = self.0.read().map_err(unavailable)?;
        session.profile.ensure_active()?;
        session.execute(app, request)
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Operation {
    Summary,
    Pick {
        kind: Picker,
    },
    Inspect {
        root: Option<PathBuf>,
        name: String,
        host: Option<String>,
    },
    Start {
        root: Option<PathBuf>,
        name: String,
        host: Option<String>,
        confirmation: Option<String>,
        switch_from: Option<PathBuf>,
    },
    Document {
        id: String,
    },
    Save {
        edits: Vec<Edit>,
    },
    MovePassage {
        from: String,
        version: String,
        to: String,
        start: usize,
        passage: String,
    },
    UndoMove {
        id: String,
    },
    Discard {
        id: String,
        version: String,
    },
    Search {
        query: String,
        #[serde(default)]
        filter: SearchFilter,
    },
    Preview {
        agent: String,
        host: String,
    },
    Review {
        options: Options,
    },
    Apply {
        options: Options,
        token: String,
    },
    History,
    Backup {
        id: String,
    },
    SetAgent {
        agent: Agent,
    },
    RemoveAgent {
        id: String,
    },
    SetGit {
        enabled: bool,
    },
    Retry {
        commit: String,
    },
    Skills,
    CompareSkill {
        id: String,
        path: PathBuf,
        file: String,
    },
    LinkSkill {
        id: String,
        apps: BTreeSet<String>,
    },
    CreateSkill {
        name: String,
        description: String,
        folder: Option<PathBuf>,
    },
    ChangeSkill {
        id: String,
        rename: Option<String>,
    },
    UndoSkill {
        id: String,
    },
    Diagnostics {
        capture: bool,
    },
    Export {
        text: String,
    },
    ExportTemplate,
    Nearby,
    Invite,
    Cancel,
    Join {
        code: String,
        name: String,
    },
    ShareChoices,
    Offer {
        selected: BTreeSet<String>,
    },
    Approve {
        request_id: String,
        selected: BTreeSet<String>,
        revision: String,
    },
    Incoming {
        id: String,
        targets: BTreeSet<String>,
        overwrite: BTreeSet<String>,
        token: Option<String>,
    },
    Refresh {
        id: String,
    },
    NextEdition {
        id: String,
    },
    Publish {
        id: String,
        revision: String,
    },
    Disconnect {
        id: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Picker {
    Folder,
    File,
    Destination,
}

fn pick(app: &AppHandle, kind: Picker) -> Result<Option<PathBuf>> {
    let picker = app.dialog().file();
    let path = match kind {
        Picker::Folder => picker.blocking_pick_folder(),
        Picker::File => picker.add_filter("Markdown", &["md"]).blocking_pick_file(),
        Picker::Destination => picker
            .add_filter("Markdown", &["md"])
            .set_file_name("Instructions.md")
            .blocking_save_file(),
    };
    path.map(|file| file.into_path().context("Choose a file on this computer."))
        .transpose()
}

impl ActiveSetup {
    fn summary(&self) -> Result<Value> {
        let profile = &self.profile;
        let mut info = json!({
            "platform": platform_name(), "system": std::env::consts::OS, "suggestion": device_name(),
            "computers": pairing::computers(profile)?, "setup": null
        });
        if !profile.path().exists() {
            return Ok(info);
        }
        let ws = profile.inspect_state()?;
        let setup = &ws.state.setup;
        let ledger = &ws.state.ledger;
        let agents = setup
            .agents
            .values()
            .map(|v| ws.status(v))
            .collect::<Vec<_>>();
        let drafts = ledger.drafts.keys().cloned().collect::<Vec<_>>();
        info["setup"] = json!({
            "host": setup.host, "name":setup.name, "root":setup.root, "external": setup.external,
            "hosts": hosts(&setup.root, &setup.host)?, "agents": agents,
            "readOnly": setup.read_only, "git": setup.git, "hasRepo": setup.external && setup.root.join(".git").exists(),
            "policy": ws.content(POLICY)?.is_some(), "drafts": drafts, "linkDrafts": ledger.link_drafts.keys().collect::<Vec<_>>(),
            "lastMove": ws.undoable_move().map(|change| json!({"id":change.id, "from":change.from, "to":change.to})),
            "pendingPush": ledger.pending_push, "pending": ledger.pending.keys().collect::<Vec<_>>(),
            "published": ledger.published, "lastRevision": ledger.last_revision
        });
        Ok(info)
    }

    pub fn execute(&self, app: &AppHandle, request: Operation) -> Result<Value> {
        use Operation::*;
        let profile = &self.profile;
        let read = || profile.inspect_state();
        let open = || profile.open();
        Ok(match request {
            Summary => self.summary()?,
            Pick { kind } => json!(pick(app, kind)?),
            Inspect { root, name, host } => {
                json!(profile.inspect(root.as_deref(), &name, host.as_deref())?)
            }
            Start { .. } => anyhow::bail!("Review this setup first."),
            Document { id } => json!(read()?.document(&id)?),
            Save { edits } => json!(open()?.edit(&edits)?),
            MovePassage {
                from,
                version,
                to,
                start,
                passage,
            } => json!(open()?.move_passage(&from, &version, &to, start, &passage)?),
            UndoMove { id } => json!(open()?.undo_move(&id)?),
            Discard { id, version } => json!(open()?.discard(&id, &version)?),
            Search { query, filter } => json!(read()?.search(&query, &filter)?),
            Preview { agent, host } => {
                let preview = read()?.preview(&agent, &host, true)?;
                json!(preview)
            }
            Review { options } => json!(read()?.review(options)?),
            Apply { options, token } => json!(open()?.confirm(options, &token)?),
            History => json!(read()?.history()?),
            Backup { id } => json!(read()?.backup(&id)?.changes),
            SetAgent { agent } => json!(open()?.set_agent(agent)?),
            RemoveAgent { id } => json!(open()?.remove_agent(&id)?),
            SetGit { enabled } => {
                let mut ws = open()?;
                if enabled {
                    ws.writable()?;
                    ensure!(
                        ws.state.setup.external,
                        "Open a trusted private repository first."
                    );
                    repository::inspect(&ws.state.setup.root, false)?;
                }
                ws.state.setup.git = enabled;
                json!(ws.save()?)
            }
            Retry { commit } => json!(open()?.retry(&commit)?),
            Skills => json!(read()?.skills()?),
            CompareSkill { id, path, file } => json!(read()?.compare_skill(&id, &path, &file)?),
            LinkSkill { id, apps } => json!(open()?.set_links(&id, apps)?),
            CreateSkill {
                name,
                description,
                folder,
            } => json!(open()?.new_skill(&name, &description, folder.as_deref())?),
            ChangeSkill { id, rename } => json!(open()?.change_skill(&id, rename.as_deref())?),
            UndoSkill { id } => json!(open()?.discard_skill(&id)?),
            Diagnostics { capture } => json!(open()?.diagnostics(capture)?),
            Export { text } => {
                let Some(path) = pick(app, Picker::Destination)? else {
                    return Ok(Value::Null);
                };
                read()?.export_document(&path, &text)?;
                json!(path)
            }
            ExportTemplate => {
                let Some(dir) = pick(app, Picker::Folder)? else {
                    return Ok(Value::Null);
                };
                read()?.export_template(&dir)?;
                json!(dir.join("SOPs template"))
            }
            Nearby => json!(self.hub.activity()?),
            Invite => json!(self.hub.invite()?),
            Cancel => json!(self.hub.cancel()?),
            Join { code, name } => json!(self.hub.request(&code, &name)?),
            ShareChoices => json!(pairing::choices(profile)?),
            Offer { selected } => json!(pairing::available(profile, &selected)?),
            Approve {
                request_id,
                selected,
                revision,
            } => json!(self.hub.approve(&request_id, &selected, &revision)?),
            Incoming {
                id,
                targets,
                overwrite,
                token,
            } => {
                let (incoming, receipt) =
                    pairing::receive(profile, &id, targets, overwrite, token.as_deref())?;
                if token.is_some() {
                    let hub = self.hub.clone();
                    std::thread::spawn(move || {
                        let _ = hub.refresh(&id);
                    });
                }
                json!({"review":incoming, "receipt":receipt})
            }
            Refresh { id } => json!(self.hub.refresh(&id)?),
            NextEdition { id } => json!(pairing::next_edition(profile, &id)?),
            Publish { id, revision } => json!(pairing::publish(profile, &id, &revision)?),
            Disconnect { id } => json!(self.hub.disconnect(&id)?),
        })
    }
}
