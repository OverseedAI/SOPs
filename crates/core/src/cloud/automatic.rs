use super::{
    directory, local,
    versions::{selected_edition, shareable},
    Connection, Session, Status, DISCONNECTED, RESUME,
};
use crate::{
    documents::likely_sensitive,
    pairing::{allowed_note, Delivery, Edition, Incoming},
    profile::{Profile, Workspace, SHARED},
    review::{Change, Kind, Review},
    storage::{fingerprint, hash, lock},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

type Hashes = BTreeMap<String, String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Tracking {
    device: String,
    pub(super) enabled: bool,
    version: Option<u64>,
    files: Hashes,
    targets: Hashes,
    queued: Hashes,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub enabled: bool,
    pub ready: bool,
    pub queued: bool,
    pub files: BTreeSet<String>,
    pub targets: BTreeSet<String>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SyncState {
    Off,
    Setup,
    Current,
    Published,
    Received,
    Review,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub state: SyncState,
    pub head: u64,
    pub message: String,
}

impl SyncReport {
    fn new(state: SyncState, head: u64, message: impl Into<String>) -> Self {
        Self {
            state,
            head,
            message: message.into(),
        }
    }

    fn review(head: u64, message: &str) -> Self {
        Self::new(SyncState::Review, head, message)
    }
}

fn hashes(files: &BTreeMap<String, String>) -> Hashes {
    files
        .iter()
        .map(|(path, text)| (path.clone(), hash(text)))
        .collect()
}

fn target_path(ws: &Workspace, id: &str) -> Result<String> {
    let agent = ws.agent(id)?;
    fingerprint(&(&ws.state.setup.host, &agent.output, &agent.skills))
}

pub(super) fn target_paths(ws: &Workspace, targets: &BTreeSet<String>) -> Result<Hashes> {
    targets
        .iter()
        .map(|id| Ok((id.clone(), target_path(ws, id)?)))
        .collect()
}

impl Tracking {
    pub(super) fn load(ws: &Workspace, device: &str) -> Self {
        ws.state
            .ledger
            .automatic_sync
            .as_ref()
            .filter(|s| s.device == device)
            .cloned()
            .unwrap_or_else(|| Self {
                device: device.to_owned(),
                enabled: true,
                version: None,
                files: Hashes::new(),
                targets: Hashes::new(),
                queued: Hashes::new(),
            })
    }

    pub(super) fn ready(&self, connection: &Connection) -> bool {
        !connection.pending
            && self.device == connection.device
            && self.version.is_some()
            && self.version == connection.applied
            && self.files.contains_key(SHARED)
    }

    fn preferences(&self, connection: &Connection) -> Preferences {
        Preferences {
            enabled: self.enabled,
            ready: self.ready(connection),
            queued: !self.queued.is_empty(),
            files: self.files.keys().cloned().collect(),
            targets: self.targets.keys().cloned().collect(),
        }
    }

    pub(super) fn skill_ids(&self, ws: &Workspace, connection: &Connection) -> BTreeSet<String> {
        if !self.ready(connection) || ws.state.setup.read_only.is_some() {
            return BTreeSet::new();
        }
        self.files
            .iter()
            .filter_map(|(path, approved)| {
                let skill = crate::documents::skill_id(path)?;
                if *path != crate::skills::skill_path(skill) {
                    return None;
                }
                let text = ws.disk(path).ok()??;
                (hash(text) == *approved).then(|| skill.to_owned())
            })
            .collect()
    }

    fn save(self, ws: &mut Workspace) -> Result<()> {
        ws.state.ledger.automatic_sync = Some(self);
        ws.save()
    }

    fn expected(&self, path: &str) -> Option<&String> {
        self.queued.get(path).or_else(|| self.files.get(path))
    }

    fn matches(&self, files: &BTreeMap<String, String>) -> bool {
        self.files.keys().eq(files.keys())
            && files
                .iter()
                .all(|(path, text)| self.expected(path) == Some(&hash(text)))
    }

    fn approved_edition(&self, ws: &Workspace, status: &Status) -> Option<Edition> {
        let selected = self.files.keys().cloned().collect();
        selected_edition(ws, status, selected)
            .ok()
            .filter(|edition| self.matches(&edition.files))
    }

    pub(crate) fn record_changes(&mut self, plan: &Review) {
        for change in plan.changes.iter().filter(|c| c.kind == Kind::Source) {
            self.queued.remove(&change.id);
            if let Some(text) = change
                .after
                .as_ref()
                .filter(|_| plan.auto_share.contains(&change.id))
            {
                self.queued.insert(change.id.clone(), hash(text));
            }
        }
    }

    pub(super) fn publication_targets(&self, ws: &Workspace) -> Result<Hashes> {
        if !self.files.is_empty() {
            return Ok(self.targets.clone());
        }
        let managed = ws
            .state
            .setup
            .agents
            .values()
            .filter(|agent| agent.enabled && ws.status(agent).verified)
            .map(|agent| agent.id.clone())
            .collect();
        target_paths(ws, &managed)
    }

    pub(super) fn compare_sources(&self, ws: &mut Workspace) {
        ws.state.ledger.incoming_hashes.extend(self.files.clone());
    }

    pub(super) fn received(
        mut self,
        ws: &mut Workspace,
        version: u64,
        files: &BTreeMap<String, String>,
        targets: Hashes,
    ) -> Result<()> {
        self.version = Some(version);
        self.files = hashes(files);
        self.targets = targets;
        self.queued.clear();
        self.save(ws)
    }
}

pub(crate) fn shared_edits(ws: &Workspace, changes: &[Change]) -> Vec<String> {
    let Some(tracking) = &ws.state.ledger.automatic_sync else {
        return vec![];
    };
    if !tracking.enabled || changes.is_empty() {
        return vec![];
    }
    let Ok(Some(conn)) = local(&ws.profile) else {
        return vec![];
    };
    if !tracking.ready(&conn) {
        return vec![];
    }
    let Ok(origin) = fingerprint(&(&conn.origin, &conn.workspace)) else {
        return vec![];
    };
    changes
        .iter()
        .filter(|change| {
            let path = &change.id;
            change.kind == Kind::Source
                && tracking.files.contains_key(path)
                && allowed_note(path)
                && shareable(ws, &origin, path)
                && change
                    .before
                    .as_ref()
                    .is_some_and(|before| tracking.expected(path) == Some(&hash(before)))
                && change.after.as_ref().is_some_and(|text| {
                    !likely_sensitive(text) && tracking.files.get(path) != Some(&hash(text))
                })
        })
        .map(|c| c.id.clone())
        .collect()
}

pub fn preferences(profile: &Profile) -> Result<Preferences> {
    let connection = local(profile)?.context(DISCONNECTED)?;
    let ws = profile.inspect_state()?;
    Ok(Tracking::load(&ws, &connection.device).preferences(&connection))
}

pub(super) fn check_device(connection: &Connection, device: &str) -> Result<()> {
    ensure!(!connection.pending, "{RESUME}");
    ensure!(
        connection.device == device,
        "The connection changed. Reopen Private sync."
    );
    Ok(())
}

pub fn set_automatic(profile: &Profile, device: &str, enabled: bool) -> Result<Preferences> {
    let _guard = lock(&directory(profile))?;
    let connection = local(profile)?.context(DISCONNECTED)?;
    check_device(&connection, device)?;
    let mut ws = profile.open()?;
    let mut tracking = Tracking::load(&ws, device);
    tracking.enabled = enabled;
    if !enabled {
        tracking.queued.clear();
    }
    let preferences = tracking.preferences(&connection);
    tracking.save(&mut ws)?;
    Ok(preferences)
}

pub(super) fn pause_after_restore(profile: &Profile, device: &str) -> Result<()> {
    let mut ws = profile.open()?;
    let mut tracking = Tracking::load(&ws, device);
    tracking.version = None;
    tracking.queued.clear();
    tracking.save(&mut ws)
}

pub(super) fn published(
    profile: &Profile,
    device: &str,
    version: u64,
    files: &BTreeMap<String, String>,
    targets: &Hashes,
) -> Result<()> {
    let mut ws = profile.open()?;
    let mut tracking = Tracking::load(&ws, device);
    tracking.version = Some(version);
    tracking.files = hashes(files);
    tracking.targets = targets.clone();
    tracking
        .queued
        .retain(|path, queued| tracking.files.get(path).is_some_and(|sent| sent != queued));
    tracking
        .save(&mut ws)
        .context("Published. Review the shared version here to resume automatic sync.")
}

const DIFFERENT: &str = "Local files differ from the last synced version. Review your files before sharing or replacing them.";
const CONCURRENT: &str =
    "Both computers saved changes. Review the shared update or publish your local version.";
const SCOPE: &str =
    "The set of shared files changed. Review the update to choose what this computer accepts.";

impl Tracking {
    fn verify_targets(&self, ws: &Workspace) -> Result<()> {
        for (id, path) in &self.targets {
            let agent = ws.agent(id)?;
            ensure!(
                agent.enabled
                    && target_path(ws, id)? == *path
                    && ws.status(agent).verified
                    && ws.preview(id, &ws.state.setup.host, false)?.text
                        == ws.state.ledger.outputs[id].text,
                "An app or its instructions changed here. Review the update before applying."
            );
        }
        Ok(())
    }

    fn verify_plan(&self, ws: &Workspace, incoming: &Incoming) -> Result<()> {
        let plan = &incoming.plan;
        ensure!(
            incoming.conflicts.is_empty()
                && incoming.drafts.is_empty()
                && plan.can_confirm()
                && plan.links.is_empty()
                && plan.retained.is_empty(),
            "This update needs your review. Your files are unchanged."
        );
        for change in &plan.changes {
            let before = change.before.as_ref().context(DIFFERENT)?;
            let after = change.after.as_ref().context(DIFFERENT)?;
            match change.kind {
                Kind::Source => ensure!(
                    self.files.get(&change.id) == Some(&hash(before))
                        && incoming.files.get(&change.id) == Some(after),
                    "{DIFFERENT}"
                ),
                Kind::Output => ensure!(
                    self.targets.contains_key(&change.id)
                        && change.previous.as_ref() == Some(before),
                    "{DIFFERENT}"
                ),
                Kind::Skill => {
                    let folder = ws.agent(&change.id)?.skills.as_ref().context(DIFFERENT)?;
                    let relative = change
                        .path
                        .strip_prefix(folder)
                        .ok()
                        .and_then(|p| p.to_str())
                        .context(DIFFERENT)?;
                    let source = format!("shared/skills/{}", relative.replace('\\', "/"));
                    ensure!(
                        self.targets.contains_key(&change.id)
                            && ws.state.ledger.copies.get(&change.path) == Some(&hash(before))
                            && self.files.get(&source) == Some(&hash(before))
                            && incoming.files.get(&source) == Some(after),
                        "Review the skill changes before updating this computer."
                    );
                }
            }
        }
        Ok(())
    }

    fn prepare_update(
        &self,
        ws: &mut Workspace,
        head: u64,
        origin: &str,
        edition: Edition,
    ) -> Result<Incoming> {
        ensure!(self.files.keys().eq(edition.files.keys()), "{SCOPE}");
        ensure!(
            self.files
                .keys()
                .all(|path| !ws.state.ledger.drafts.contains_key(path)),
            "A shared file has a private draft here. Review the update before applying."
        );
        self.verify_targets(ws)?;
        self.compare_sources(ws);
        let setup = ws.state.setup.clone();
        let id = fingerprint(&(&self.device, head))?;
        let (incoming, _) = Delivery {
            id: &id,
            source: Some(origin),
            edition,
        }
        .review(
            ws,
            self.targets.keys().cloned().collect(),
            BTreeSet::new(),
            None,
            || Ok(()),
        )?;
        ws.state.setup = setup;
        self.verify_plan(ws, &incoming)?;
        Ok(incoming)
    }
}

fn receive_latest(session: &mut Session<'_>, status: &Status) -> Result<SyncReport> {
    let head = status.head;
    let edition = session.checkout(head)?;
    if session.status()?.head != head {
        return Ok(SyncReport::review(
            head,
            "A newer version arrived. Check again to get the latest changes.",
        ));
    }
    let origin = fingerprint(&(&status.origin, &status.workspace))?;
    let mut ws = session.profile.open()?;
    let tracking = Tracking::load(&ws, &status.device);
    ensure!(
        tracking.enabled && tracking.ready(&session.record.connection),
        "Private sync changed. Check again."
    );
    if !tracking.files.keys().eq(edition.files.keys()) {
        return Ok(SyncReport::review(head, SCOPE));
    }
    if tracking.approved_edition(&ws, status).is_none() {
        return Ok(SyncReport::review(head, DIFFERENT));
    }
    let targets = tracking.targets.clone();
    let files = if tracking.matches(&edition.files) {
        edition.files
    } else if !tracking.queued.is_empty() {
        return Ok(SyncReport::review(head, CONCURRENT));
    } else {
        let incoming = match tracking.prepare_update(&mut ws, head, &origin, edition) {
            Ok(incoming) => incoming,
            Err(reason) => return Ok(SyncReport::review(head, &reason.to_string())),
        };
        incoming.commit(&mut ws, Some(&origin), &incoming.plan.token, || Ok(()))?;
        incoming.files
    };
    session.record.connection.applied = Some(head);
    session
        .save()
        .context("Check History before retrying. The sync record could not be saved.")?;
    tracking.received(&mut ws, head, &files, targets)?;
    Ok(SyncReport::new(
        SyncState::Received,
        head,
        format!("Synced version {head} on this computer."),
    ))
}

pub fn sync(profile: &Profile, device: &str) -> Result<SyncReport> {
    let connection = local(profile)?.context(DISCONNECTED)?;
    check_device(&connection, device)?;
    profile.ensure_active()?;
    let off = || {
        SyncReport::new(
            SyncState::Off,
            connection.applied.unwrap_or_default(),
            "Automatic sync is off on this computer.",
        )
    };
    if !preferences(profile)?.enabled {
        return Ok(off());
    }
    let mut session = Session::start(profile)?;
    check_device(&session.record.connection, device)?;
    let status = session.status()?;
    if status.skills && session.record.connection.withdrawing_skill_report {
        session.withdraw_skill_report()?;
    }
    let head = status.head;
    let ws = profile.inspect_state()?;
    let tracking = Tracking::load(&ws, device);
    if !tracking.enabled {
        return Ok(off());
    }
    if head == 0 {
        return Ok(SyncReport::new(
            SyncState::Setup,
            head,
            "Publish the first version to start automatic sync.",
        ));
    }
    if !tracking.ready(&session.record.connection) {
        return Ok(SyncReport::review(
            head,
            "Review the latest version once to start automatic sync here.",
        ));
    }
    if Some(head) != tracking.version {
        return receive_latest(&mut session, &status);
    }
    let Some(edition) = tracking.approved_edition(&ws, &status) else {
        return Ok(SyncReport::review(head, DIFFERENT));
    };
    if tracking.queued.is_empty() {
        return Ok(SyncReport::new(
            SyncState::Current,
            head,
            format!("Up to date · Version {head}"),
        ));
    }
    profile.ensure_active()?;
    let version = session.append(head, &edition, true)?;
    published(profile, device, version, &edition.files, &tracking.targets)?;
    Ok(SyncReport::new(
        SyncState::Published,
        version,
        format!("Shared version {version}."),
    ))
}
