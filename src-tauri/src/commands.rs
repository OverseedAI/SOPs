use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sops_core::{
    documents::Edit,
    pairing::{self, Hub},
    profile::{device_name, hosts, platform_name, Agent, Profile, POLICY},
    repository,
    review::Options,
};
use std::{collections::BTreeSet, path::PathBuf};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[derive(Clone)]
pub struct Desktop {
    pub profile: Profile,
    pub hub: Hub,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Operation {
    Summary,
    Pick {
        kind: Picker,
    },
    Inspect {
        root: PathBuf,
        name: String,
        host: Option<String>,
    },
    Start {
        root: Option<PathBuf>,
        name: String,
        host: Option<String>,
        confirmation: Option<String>,
    },
    Document {
        id: String,
    },
    Save {
        edits: Vec<Edit>,
    },
    Discard {
        id: String,
        version: String,
    },
    Search {
        query: String,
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
    Offer {
        skills: BTreeSet<String>,
    },
    Approve {
        request_id: String,
        skills: BTreeSet<String>,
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

impl Desktop {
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
                json!(profile.inspect(Some(&root), &name, host.as_deref())?)
            }
            Start {
                root,
                name,
                host,
                confirmation,
            } => {
                drop(profile.start(
                    root.as_deref(),
                    &name,
                    host.as_deref(),
                    confirmation.as_deref(),
                )?);
                self.summary()?
            }
            Document { id } => json!(read()?.document(&id)?),
            Save { edits } => json!(open()?.edit(&edits)?),
            Discard { id, version } => json!(open()?.discard(&id, &version)?),
            Search { query } => json!(read()?.search(&query)?),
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
            Offer { skills } => json!(pairing::available(profile, &skills)?),
            Approve {
                request_id,
                skills,
                revision,
            } => json!(self.hub.approve(&request_id, &skills, &revision)?),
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
