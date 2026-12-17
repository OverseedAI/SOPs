use super::{
    automatic, crypto::valid_id, local, Device, Session, Status, DISCONNECTED, INCONSISTENT,
};
use crate::{
    history::Receipt,
    pairing::{allowed_note, applied_notes, Delivery, Edition, Incoming},
    profile::{Profile, Workspace, SHARED},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize)]
pub struct Version {
    pub version: u64,
    pub device: String,
    pub created: u64,
    #[serde(skip_serializing)]
    request: String,
}

#[derive(Serialize)]
pub struct Publication {
    pub token: String,
    pub parent: u64,
    pub recipients: Vec<Device>,
    pub before: Option<Edition>,
    pub after: Edition,
    pub published: Option<u64>,
    pub targets: BTreeSet<String>,
    pub automatic: bool,
}

fn context(workspace: &str, device: &str, version: u64, request: &str) -> String {
    format!("sops:v1:version:{workspace}:{device}:{version}:{request}")
}

impl Session<'_> {
    pub(super) fn checkout(&self, number: u64) -> Result<Edition> {
        ensure!(
            (1..=10000).contains(&number),
            "Choose an available version."
        );
        #[derive(Deserialize)]
        struct Snapshot {
            #[serde(flatten)]
            meta: Version,
            payload: String,
        }
        let data: Snapshot = self
            .service
            .get(&self.credentials, &format!("versions/{number}"))?;
        let meta = data.meta;
        ensure!(
            meta.version == number && valid_id(&meta.device) && valid_id(&meta.request),
            "{INCONSISTENT}"
        );
        let aad = context(
            &self.record.connection.workspace,
            &meta.device,
            number,
            &meta.request,
        );
        let bytes = self.credentials.open(&aad, &data.payload)?;
        let edition: Edition = serde_json::from_slice(&bytes).context(INCONSISTENT)?;
        edition.validate()?;
        Ok(edition)
    }

    pub(super) fn append(
        &mut self,
        parent: u64,
        edition: &Edition,
        from_disk: bool,
    ) -> Result<u64> {
        let conn = &self.record.connection;
        let request = Uuid::new_v4().to_string();
        let aad = context(&conn.workspace, &conn.device, parent + 1, &request);
        let clear = Zeroizing::new(serde_json::to_vec(edition)?);
        let payload = self.credentials.seal(&aad, &clear)?;
        #[derive(Deserialize)]
        struct ResultVersion {
            version: u64,
        }
        let data = json!({"parent":parent,"request":request,"payload":payload});
        let result: ResultVersion = self.service.post(&self.credentials, "versions", &data)?;
        ensure!(result.version == parent + 1, "{INCONSISTENT}");
        self.record.highest = result.version;
        if from_disk {
            self.record.connection.applied = Some(result.version);
        }
        self.save().context("Published, but the local record could not be saved. Refresh to check the shared version.")?;
        Ok(result.version)
    }
}

pub fn history(profile: &Profile, before: Option<u64>) -> Result<Vec<Version>> {
    let session = Session::start(profile)?;
    #[derive(Deserialize)]
    struct Page {
        versions: Vec<Version>,
    }
    let path = before
        .map(|n| format!("versions?before={n}"))
        .unwrap_or_else(|| "versions".into());
    let page: Page = session.service.get(&session.credentials, &path)?;
    let mut previous = before.unwrap_or(10001);
    for item in &page.versions {
        ensure!(
            item.version > 0
                && item.version < previous
                && valid_id(&item.device)
                && valid_id(&item.request),
            "{INCONSISTENT}"
        );
        previous = item.version;
    }
    Ok(page.versions)
}

pub fn version(profile: &Profile, number: u64) -> Result<Edition> {
    Session::start(profile)?.checkout(number)
}

pub(super) fn shareable(ws: &Workspace, origin: &str, path: &str) -> bool {
    let ledger = &ws.state.ledger;
    !ledger.received.contains(path)
        || ledger
            .cloud_origins
            .get(path)
            .is_some_and(|saved| saved == origin)
}

pub fn choices(profile: &Profile) -> Result<Vec<String>> {
    let conn = local(profile)?.context(DISCONNECTED)?;
    let ws = profile.inspect_state()?;
    ws.writable()?;
    let key = fingerprint(&(&conn.origin, &conn.workspace))?;
    Ok(applied_notes(&ws)?
        .into_iter()
        .filter(|path| shareable(&ws, &key, path))
        .collect())
}

pub(super) fn selected_edition(
    ws: &Workspace,
    status: &Status,
    selected: BTreeSet<String>,
) -> Result<Edition> {
    ws.writable()?;
    let origin = fingerprint(&(&status.origin, &status.workspace))?;
    let mut files = BTreeMap::new();
    for path in selected.into_iter().chain([SHARED.to_owned()]) {
        ensure!(
            allowed_note(&path) && shareable(ws, &origin, &path),
            "Share only your own instructions and text skills, or files from this workspace."
        );
        let text = ws
            .disk(&path)?
            .context("Apply each selected file here first, or remove it from this version.")?;
        ensure!(
            !crate::documents::likely_sensitive(&text),
            "{path} may contain a credential. Remove it before sharing."
        );
        files.insert(path, text);
    }
    let edition = Edition {
        name: status
            .devices
            .iter()
            .find(|d| d.device == status.device)
            .context(INCONSISTENT)?
            .name
            .clone(),
        revision: fingerprint(&files)?,
        files,
    };
    edition.validate()?;
    Ok(edition)
}

pub fn publish(
    profile: &Profile,
    selected: BTreeSet<String>,
    restore: Option<u64>,
    confirm: Option<&str>,
) -> Result<Publication> {
    let mut session = Session::start(profile)?;
    let status = session.status()?;
    let parent = status.head;
    let before = (parent > 0).then(|| session.checkout(parent)).transpose()?;
    let key = fingerprint(&(&status.origin, &status.workspace))?;
    let ws = profile.inspect_state()?;
    let tracking = automatic::Tracking::load(&ws, &status.device);
    let targets = if restore.is_some() {
        BTreeMap::new()
    } else {
        tracking.publication_targets(&ws)?
    };
    let after = if let Some(version) = restore {
        ensure!(
            selected.is_empty() && version < parent,
            "Choose an earlier version to restore."
        );
        session.checkout(version)?
    } else {
        selected_edition(&ws, &status, selected)?
    };
    let token = fingerprint(&(
        "cloud-publish",
        &key,
        &status.device,
        &status.devices,
        parent,
        before.as_ref().map(|e| &e.revision),
        &after,
        restore,
        &targets,
        tracking.enabled,
    ))?;
    let published = if let Some(approval) = confirm {
        ensure!(
            approval == token,
            "Your files, shared version or connected computers changed. Review again before publishing."
        );
        ensure!(
            !before
                .as_ref()
                .is_some_and(|e| e.revision == after.revision),
            "These files are already published."
        );
        profile.ensure_active()?;
        let version = session.append(parent, &after, restore.is_none())?;
        if restore.is_some() {
            automatic::pause_after_restore(profile, &status.device)?;
        } else {
            automatic::published(profile, &status.device, version, &after.files, &targets)?;
        }
        Some(version)
    } else {
        None
    };
    Ok(Publication {
        token,
        parent,
        recipients: status.devices,
        before,
        after,
        published,
        targets: targets.into_keys().collect(),
        automatic: tracking.enabled,
    })
}

pub fn receive(
    profile: &Profile,
    version: u64,
    targets: BTreeSet<String>,
    overwrite: BTreeSet<String>,
    confirm: Option<&str>,
) -> Result<(Incoming, Option<Receipt>)> {
    let mut session = Session::start(profile)?;
    let status = session.status()?;
    ensure!(
        version == status.head,
        "The shared version changed. Review the latest version before applying."
    );
    let edition = session.checkout(version)?;
    let source = fingerprint(&(&status.origin, &status.workspace))?;
    let id = fingerprint(&(&status.device, version))?;
    let mut ws = profile.open()?;
    let tracking = automatic::Tracking::load(&ws, &status.device);
    tracking.compare_sources(&mut ws);
    let approved = automatic::target_paths(&ws, &targets)?;
    let incoming = Delivery {
        id: &id,
        source: Some(&source),
        edition,
    }
    .review(&mut ws, targets, overwrite, confirm, || {
        ensure!(
            session.status()?.head == version,
            "A newer version is available. Review it before applying."
        );
        Ok(())
    })?;
    if incoming.1.is_some() {
        session.record.connection.applied = Some(version);
        session.save().context("Applied locally. Check History before retrying because the connection record could not be saved.")?;
        tracking.received(&mut ws, version, &incoming.0.files, approved)?;
    }
    Ok(incoming)
}
