pub(crate) mod automatic;
mod crypto;
mod http;
mod skills;
mod versions;

pub use automatic::{preferences, set_automatic, sync, Preferences, SyncReport, SyncState};
pub use skills::{
    request_skill, resolve_skill_request, set_skill_reporting, skill_activity, RequestReview,
    SkillActivity, SkillChange, SkillDecision,
};
pub use versions::{choices, history, publish, receive, version, Publication, Version};

use crate::{
    profile::{valid_display, Profile},
    storage::*,
};
use anyhow::{anyhow, ensure, Context, Result};
use crypto::{valid_id, validate_origin, Credentials, Invitation, Vault};
use http::Service;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;
use zeroize::Zeroizing;

const INCONSISTENT: &str =
    "This workspace could not be verified. Check the invitation and try again.";
const DISCONNECTED: &str = "Connect to private sync on this computer first.";
const RESUME:&str="Finish connecting with the original invitation, or forget this connection before using a different one.";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub origin: String,
    pub workspace: String,
    pub device: String,
    pub pending: bool,
    pub applied: Option<u64>,
    #[serde(default)]
    pub skill_reporting: bool,
    #[serde(default)]
    pub withdrawing_skill_report: bool,
}

#[derive(Serialize, Deserialize)]
struct Record {
    connection: Connection,
    pending: Option<Enrollment>,
    #[serde(default)]
    highest: u64,
}

#[derive(Serialize, Deserialize)]
struct Enrollment {
    label: String,
    proof: String,
}

#[derive(Serialize, Deserialize)]
pub struct Invite {
    pub id: String,
    pub expires: u64,
    pub recovery: bool,
}

#[derive(Serialize)]
pub struct Device {
    pub device: String,
    pub name: String,
    pub owner: bool,
}

#[derive(Serialize)]
pub struct Status {
    pub origin: String,
    pub workspace: String,
    pub device: String,
    pub owner: bool,
    pub head: u64,
    pub applied: Option<u64>,
    pub devices: Vec<Device>,
    pub invites: Vec<Invite>,
    pub skills: bool,
}

#[derive(Deserialize)]
struct RemoteStatus {
    workspace: String,
    device: String,
    owner: bool,
    head: u64,
    devices: Vec<RemoteDevice>,
    invites: Vec<Invite>,
    #[serde(default)]
    skills: bool,
}

#[derive(Deserialize)]
struct RemoteDevice {
    device: String,
    label: String,
    owner: bool,
}

fn directory(profile: &Profile) -> PathBuf {
    profile.data.join("cloud")
}

fn file(profile: &Profile) -> PathBuf {
    directory(profile).join("connection.json")
}

fn record(profile: &Profile) -> Result<Option<Record>> {
    let Some(record): Option<Record> = json(&file(profile))? else {
        return Ok(None);
    };
    let conn = &record.connection;
    validate_origin(profile, &conn.origin)?;
    ensure!(
        valid_id(&conn.device)
            && valid_id(&conn.workspace)
            && conn.pending == record.pending.is_some(),
        "{INCONSISTENT}"
    );
    Ok(Some(record))
}

pub fn local(profile: &Profile) -> Result<Option<Connection>> {
    Ok(record(profile)?.map(|record| record.connection))
}

pub fn inspect_code(profile: &Profile, code: &str) -> Result<String> {
    Ok(Invitation::parse(profile, code)?.origin.clone())
}

pub fn read_code(path: &Path) -> Result<String> {
    read_text(path, 2048)?.context("Choose a SOPs invitation file.")
}

pub fn invitation_review(profile: &Profile, code: &str) -> Result<(String, String)> {
    Ok((inspect_code(profile, code)?, hash(code.trim().as_bytes())))
}

fn label_context(workspace: &str, device: &str) -> String {
    format!("sops:v1:computer:{workspace}:{device}")
}

pub fn join(profile: &Profile, code: &str, name: &str) -> Result<Connection> {
    let name = name.trim();
    ensure!(valid_display(name), "Choose a short computer name.");
    let invite = Invitation::parse(profile, code)?;
    let _guard = lock(&directory(profile))?;
    profile.ensure_active()?;
    profile.inspect_state()?.writable()?;
    let proof = hash(code.trim().as_bytes());
    let service = Service::new(&invite.origin)?;
    let mut record = match record(profile)? {
        Some(saved) => {
            ensure!(
                saved.connection.pending,
                "This setup is already connected. Disconnect it before joining another workspace."
            );
            ensure!(
                saved.connection.origin == invite.origin
                    && saved.connection.workspace == invite.workspace
                    && saved.pending.as_ref().is_some_and(|e| e.proof == proof),
                "{RESUME}"
            );
            saved
        }
        None => {
            let connection = Connection {
                origin: invite.origin.clone(),
                workspace: invite.workspace.clone(),
                device: Uuid::new_v4().to_string(),
                pending: true,
                applied: None,
                skill_reporting: false,
                withdrawing_skill_report: false,
            };
            let wrapped = invite
                .key
                .as_ref()
                .map(|_| service.wrapped_key(&invite.workspace, &invite.code))
                .transpose()?;
            let credentials = Credentials::create(&invite, wrapped.as_deref())?;
            let label = credentials.seal(
                &label_context(&connection.workspace, &connection.device),
                name.as_bytes(),
            )?;
            let saved = Record {
                connection,
                pending: Some(Enrollment { label, proof }),
                highest: 0,
            };
            let vault = Vault::for_device(profile, &saved.connection)?;
            vault.store(&credentials)?;
            if let Err(error) = write_json(&file(profile), &saved) {
                let _ = vault.remove();
                return Err(error);
            }
            saved
        }
    };
    let conn = &record.connection;
    let pending = record.pending.as_ref().context(RESUME)?;
    let credentials = Vault::for_device(profile, conn)?.read()?;
    let label = credentials.open(
        &label_context(&conn.workspace, &conn.device),
        &pending.label,
    )?;
    ensure!(label.as_slice() == name.as_bytes(), "{RESUME}");
    service.enroll(&json!({
        "workspace":conn.workspace,"device":conn.device,"label":pending.label,
        "code":invite.code,"initial":invite.key.is_none(),"token_hash":hash(credentials.token().as_bytes())
    }))?;
    record.pending = None;
    record.connection.pending = false;
    write_json(&file(profile), &record)?;
    Ok(record.connection)
}

struct Session<'a> {
    profile: &'a Profile,
    _guard: fs::File,
    record: Record,
    service: Service,
    credentials: Credentials,
}

impl<'a> Session<'a> {
    fn start(profile: &'a Profile) -> Result<Self> {
        let guard = lock(&directory(profile))?;
        profile.ensure_active()?;
        let record = record(profile)?.context(DISCONNECTED)?;
        let conn = &record.connection;
        ensure!(!conn.pending, "{RESUME}");
        Ok(Self {
            profile,
            _guard: guard,
            credentials: Vault::for_device(profile, conn)?.read()?,
            service: Service::new(&conn.origin)?,
            record,
        })
    }

    fn save(&self) -> Result<()> {
        write_json(&file(self.profile), &self.record)
    }

    fn status(&mut self) -> Result<Status> {
        let remote: RemoteStatus = self.service.get(&self.credentials, "status")?;
        let conn = &self.record.connection;
        ensure!(
            remote.workspace == conn.workspace
                && remote.device == conn.device
                && remote
                    .devices
                    .iter()
                    .any(|d| d.device == conn.device && d.owner == remote.owner)
                && remote.invites.iter().all(|i| valid_id(&i.id))
                && remote.head <= 10000,
            "{INCONSISTENT}"
        );
        ensure!(
            remote.head >= self.record.highest,
            "The service reported an older history. Check with the owner before continuing."
        );
        let mut devices = vec![];
        for remote_device in remote.devices {
            let RemoteDevice {
                device,
                label,
                owner,
            } = remote_device;
            ensure!(valid_id(&device) && label.len() <= 700, "{INCONSISTENT}");
            let name = self
                .credentials
                .open(&label_context(&conn.workspace, &device), &label)
                .ok()
                .and_then(|clear| std::str::from_utf8(&clear).ok().map(str::to_owned))
                .filter(|label| valid_display(label));
            ensure!(name.is_some() || device != conn.device, "{INCONSISTENT}");
            devices.push(Device {
                device,
                name: name.unwrap_or_else(|| "Unverified computer".into()),
                owner,
            });
        }
        if remote.head > self.record.highest {
            self.record.highest = remote.head;
            self.save()?;
        }
        Ok(Status {
            origin: conn.origin.clone(),
            workspace: remote.workspace,
            device: remote.device,
            owner: remote.owner,
            head: remote.head,
            applied: conn.applied,
            devices,
            invites: remote.invites,
            skills: remote.skills,
        })
    }
}

pub fn status(profile: &Profile) -> Result<Status> {
    Session::start(profile)?.status()
}

fn invite(profile: &Profile, recovery: bool) -> Result<(Invite, String)> {
    let session = Session::start(profile)?;
    let (invitation, wrapped) = session.credentials.invitation(&session.record.connection)?;
    let id = Uuid::new_v4().to_string();
    #[derive(Deserialize)]
    struct Issued {
        expires: u64,
    }
    let issued: Issued = session.service.post(
        &session.credentials,
        "invites",
        &json!({
            "id":id,"code_hash":hash(invitation.code.as_bytes()),"recovery":recovery,"wrapped":wrapped
        }),
    )?;
    Ok((
        Invite {
            id,
            expires: issued.expires,
            recovery,
        },
        invitation.encode()?,
    ))
}

pub fn invite_file(profile: &Profile, recovery: bool, destination: &Path) -> Result<Invite> {
    check_path(destination)?;
    let setup = profile.inspect_state()?.state.setup;
    ensure!(
        !within(destination, &profile.base)
            && !within(destination, &setup.root)
            && setup.agents.values().all(|agent| {
                !same_location(destination, &agent.output)
                    && !agent
                        .skills
                        .as_ref()
                        .is_some_and(|root| within(destination, root))
            }),
        "Save this private file outside your SOPs setup and assistant files."
    );
    ensure!(
        !destination.try_exists()?,
        "Choose a new file for this invitation."
    );
    let (details, code) = invite(profile, recovery)?;
    let secret = Zeroizing::new(code);
    if let Err(error) = atomic(destination, secret.as_bytes(), true) {
        let _ = revoke(profile, &details.id, true);
        return Err(error);
    }
    Ok(details)
}

pub fn revoke(profile: &Profile, id: &str, invitation: bool) -> Result<()> {
    let session = Session::start(profile)?;
    ensure!(
        valid_id(id) && (invitation || id != session.record.connection.device),
        "Choose a different computer or use Disconnect here."
    );
    let section = if invitation { "invites" } else { "devices" };
    session
        .service
        .delete(&session.credentials, &format!("{section}/{id}"))
}

pub fn leave(profile: &Profile, forget: bool) -> Result<()> {
    let _guard = lock(&directory(profile))?;
    profile.ensure_active()?;
    let conn = local(profile)?.context(DISCONNECTED)?;
    let vault = Vault::for_device(profile, &conn)?;
    if !forget {
        let credentials = vault.read()?;
        Service::new(&conn.origin)?.delete(&credentials, &format!("devices/{}", conn.device))?;
    }
    vault.remove()?;
    fs::remove_file(file(profile)).map_err(|_| {
        anyhow!("This computer lost access. Forget the connection to finish disconnecting.")
    })?;
    Ok(())
}
