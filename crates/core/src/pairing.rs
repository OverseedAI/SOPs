use crate::{
    documents::{likely_sensitive, skill_id, valid_source},
    history::Receipt,
    profile::{valid_display, Profile, Workspace, SHARED},
    review::{Options, Review},
    storage::*,
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sops_nearby::{Channel, Identity, Server};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const TRANSFER_LIMIT: usize = 6 * 1024 * 1024;
const EXPIRED: &str = "This invitation expired. Get a new code on the other computer.";
const OFFLINE: &str = "Make sure both apps are open on the same local network, then try again.";
const NOT_ALLOWED: &str = "This request is no longer active.";
const INVITATION_SECONDS: u64 = 600;
const HANDSHAKE_LIMIT: u8 = 5;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edition {
    pub name: String,
    pub revision: String,
    pub files: BTreeMap<String, String>,
}

pub(crate) fn allowed_note(id: &str) -> bool {
    valid_source(id)
        && (id == SHARED
            || id.starts_with("agents/")
            || (skill_id(id).is_some() && (id.ends_with(".md") || id.ends_with(".txt"))))
}

impl Edition {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            valid_display(&self.name)
                && self.files.contains_key(SHARED)
                && self.files.len() <= 256
                && self.revision == fingerprint(&self.files)?
                && serde_json::to_vec(self)?.len() <= TRANSFER_LIMIT,
            "This edition is incomplete or too large."
        );
        let mut paths = BTreeSet::new();
        for (path, content) in &self.files {
            let has_main = skill_id(path)
                .is_none_or(|id| self.files.contains_key(&crate::skills::skill_path(id)));
            ensure!(
                allowed_note(path)
                    && paths.insert(path.to_lowercase())
                    && has_main
                    && !content.contains('\0')
                    && content.len() as u64 <= FILE_LIMIT
                    && !likely_sensitive(content),
                "A shared file is unsupported or may contain private information."
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
enum CheckState {
    #[default]
    Waiting,
    Verified,
    Recheck,
}

#[derive(Clone, Serialize, Deserialize)]
struct Contact {
    key: String,
    id: String,
    name: String,
    sending: bool,
    approved: BTreeSet<String>,
    edition: Edition,
    accepted: Option<String>,
    checked: Option<u64>,
    verified: Option<String>,
    #[serde(default)]
    state: CheckState,
    last_contact: u64,
    local_name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub id: String,
    pub name: String,
    pub status: String,
    pub sending: bool,
    pub files: Vec<String>,
    pub expected: String,
    pub verified: Option<String>,
    pub checked: Option<u64>,
    pub last_contact: u64,
    pub incoming: bool,
}

type Book = BTreeMap<String, Contact>;

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Message {
    Request { name: String },
    Decline,
    Share { edition: Edition },
    Check { verified: Option<String> },
    Current,
    Leave,
}

fn wire_send(channel: &mut Channel, message: &Message) -> Result<()> {
    channel
        .send(&serde_json::to_vec(message)?)
        .map_err(|e| anyhow!(e))
}

fn wire_recv(channel: &mut Channel, seconds: u64) -> Result<Message> {
    let bytes = channel
        .recv(Duration::from_secs(seconds))
        .map_err(|e| anyhow!(e))?;
    serde_json::from_slice(&bytes).context("This computer sent an unsupported message.")
}

fn book_path(profile: &Profile) -> PathBuf {
    profile.data.join("connections/peers.json")
}

fn book(profile: &Profile) -> Result<Book> {
    Ok(json(&book_path(profile))?.unwrap_or_default())
}

fn edit_book<T>(profile: &Profile, edit: impl FnOnce(&mut Book) -> Result<T>) -> Result<T> {
    let _guard = lock(&profile.data.join("connections"))?;
    let mut peers = book(profile)?;
    let value = edit(&mut peers)?;
    write_json(&book_path(profile), &peers)?;
    Ok(value)
}

fn identity(profile: &Profile) -> Result<Identity> {
    #[cfg(feature = "disposable-test")]
    if profile.disposable {
        return Identity::ephemeral().map_err(|e| anyhow!(e));
    }
    ensure!(
        !profile.disposable,
        "This isolated profile cannot use your credential store."
    );
    let _guard = lock(&profile.data.join("connections"))?;
    Identity::open(&profile.data).map_err(|e| anyhow!(e))
}

pub fn computers(profile: &Profile) -> Result<Vec<Computer>> {
    Ok(book(profile)?
        .into_values()
        .map(|c| {
            let recheck = c.state == CheckState::Recheck;
            let incoming =
                !c.sending && (recheck || c.accepted.as_ref() != Some(&c.edition.revision));
            let status = if recheck {
                "Needs a local check"
            } else if incoming {
                "Ready to review"
            } else if c.state == CheckState::Verified
                && c.verified.as_ref() == Some(&c.edition.revision)
            {
                "Verified"
            } else if c.sending {
                "Published, awaiting check-in"
            } else {
                "Saved here"
            };
            Computer {
                id: c.id,
                name: c.name,
                status: status.into(),
                sending: c.sending,
                files: c.approved.into_iter().collect(),
                expected: c.edition.revision,
                verified: c.verified,
                checked: c.checked,
                last_contact: c.last_contact,
                incoming,
            }
        })
        .collect())
}

pub fn choices(profile: &Profile) -> Result<Vec<String>> {
    let ws = profile.inspect_state()?;
    ws.writable()?;
    let mut paths = applied_notes(&ws)?;
    paths.retain(|path| !ws.state.ledger.received.contains(path));
    Ok(paths)
}

pub(crate) fn applied_notes(ws: &Workspace) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    for agent in ws.state.setup.agents.keys() {
        let path = format!("agents/{agent}/extra.md");
        if ws.disk(&path)?.is_some_and(|text| !text.trim().is_empty()) {
            paths.push(path);
        }
    }
    paths.extend(
        ws.applied_skill_files()?
            .into_iter()
            .filter(|path| allowed_note(path)),
    );
    Ok(paths)
}

pub fn available(profile: &Profile, selected: &BTreeSet<String>) -> Result<Edition> {
    let ws = profile.inspect_state()?;
    ws.writable()?;
    ensure!(
        selected.iter().all(|id| allowed_note(id)),
        "Only app additions and selected skill notes can be shared."
    );
    let paths = std::iter::once(SHARED.to_owned()).chain(selected.iter().cloned());
    edition(&ws, paths)
}

fn edition(ws: &Workspace, paths: impl IntoIterator<Item = String>) -> Result<Edition> {
    let mut files = BTreeMap::new();
    for path in paths {
        let text = ws
            .disk(&path)?
            .context("Apply your instructions locally before sharing them.")?;
        ws.ensure_shareable(&path, &text)?;
        files.insert(path, text);
    }
    let edition = Edition {
        name: ws.state.setup.name.clone(),
        revision: fingerprint(&files)?,
        files,
    };
    edition.validate()?;
    Ok(edition)
}

pub fn next_edition(profile: &Profile, id: &str) -> Result<Edition> {
    let peer = book(profile)?
        .remove(id)
        .filter(|c| c.sending)
        .context(NOT_ALLOWED)?;
    edition(&profile.inspect_state()?, peer.approved)
}

pub fn publish(profile: &Profile, id: &str, revision: &str) -> Result<()> {
    let edition = next_edition(profile, id)?;
    ensure!(
        revision == edition.revision,
        "Your files changed. Review them again."
    );
    edit_book(profile, |peers| {
        let contact = peers
            .get_mut(id)
            .filter(|c| c.sending)
            .context(NOT_ALLOWED)?;
        ensure!(
            contact.approved.iter().eq(edition.files.keys()),
            "The approved file list changed."
        );
        contact.state = CheckState::Waiting;
        contact.edition = edition;
        Ok(())
    })
}

fn ask(identity: &Identity, code: &str, name: &str) -> Result<(String, Edition)> {
    ensure!(valid_display(name), "Enter a short computer name.");
    let mut channel = identity.join(code).map_err(|e| {
        anyhow!("Couldn’t join. Check the six-digit code and local network access. {e}")
    })?;
    wire_send(
        &mut channel,
        &Message::Request {
            name: name.to_owned(),
        },
    )?;
    let Message::Share { edition } = wire_recv(&mut channel, INVITATION_SECONDS)? else {
        bail!("The other computer declined the request. No files changed.");
    };
    edition.validate()?;
    Ok((channel.peer_id(), edition))
}

fn store_incoming(profile: &Profile, key: String, edition: Edition, name: &str) -> Result<String> {
    edit_book(profile, |peers| {
        let old = peers.values().find(|c| c.key == key);
        ensure!(
            !old.is_some_and(|c| c.sending),
            "This computer is already connected as a recipient."
        );
        let id = old
            .map(|c| c.id.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        peers.insert(
            id.clone(),
            Contact {
                id: id.clone(),
                key,
                name: edition.name.clone(),
                sending: false,
                approved: edition.files.keys().cloned().collect(),
                edition,
                accepted: old.and_then(|c| c.accepted.clone()),
                verified: old.and_then(|c| c.verified.clone()),
                state: CheckState::Waiting,
                checked: old.and_then(|c| c.checked),
                last_contact: now(),
                local_name: name.to_string(),
            },
        );
        Ok(id)
    })
}

pub fn join(profile: &Profile, code: &str, name: &str) -> Result<String> {
    let (peer, edition) = ask(&identity(profile)?, code, name)?;
    store_incoming(profile, peer, edition, name)?;
    Ok("Request approved. Open SOPs on this computer to review the files. No instructions have changed.".into())
}

pub fn incoming(profile: &Profile, id: &str) -> Result<Edition> {
    let peer = book(profile)?
        .remove(id)
        .filter(|c| !c.sending)
        .context(NOT_ALLOWED)?;
    peer.edition.validate()?;
    Ok(peer.edition)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incoming {
    pub plan: Review,
    pub name: String,
    pub files: BTreeMap<String, String>,
    pub apps: Vec<crate::documents::AppStatus>,
    pub conflicts: Vec<String>,
    pub drafts: BTreeMap<String, Option<String>>,
}

pub fn receive(
    profile: &Profile,
    id: &str,
    targets: BTreeSet<String>,
    overwrite: BTreeSet<String>,
    confirm: Option<&str>,
) -> Result<(Incoming, Option<Receipt>)> {
    let peer = book(profile)?
        .remove(id)
        .filter(|c| !c.sending)
        .context(NOT_ALLOWED)?;
    let mut ws = profile.for_incoming(&peer.local_name)?;
    let revision = peer.edition.revision.clone();
    let update = Delivery {
        id,
        source: None,
        edition: peer.edition,
    };
    let review = update.review(&mut ws, targets, overwrite, confirm, || {
        ensure!(
            incoming(profile, id)?.revision == revision,
            "A newer update is ready. Review that edition first."
        );
        Ok(())
    })?;
    if review.1.is_some() {
        let verified = !review.0.plan.outputs.is_empty();
        edit_book(profile, |peers| {
            let contact = peers.get_mut(id).context(NOT_ALLOWED)?;
            contact.accepted = Some(revision.clone());
            contact.state = if verified {
                CheckState::Verified
            } else {
                CheckState::Waiting
            };
            if verified {
                contact.verified = Some(revision.clone());
                contact.checked = Some(now());
            }
            Ok(())
        })?;
    }
    Ok(review)
}

pub(crate) struct Delivery<'a> {
    pub id: &'a str,
    pub source: Option<&'a str>,
    pub edition: Edition,
}

impl Delivery<'_> {
    pub fn review(
        self,
        ws: &mut Workspace,
        targets: BTreeSet<String>,
        overwrite: BTreeSet<String>,
        confirm: Option<&str>,
        verify: impl FnOnce() -> Result<()>,
    ) -> Result<(Incoming, Option<Receipt>)> {
        self.edition.validate()?;
        let local = ws.state.ledger.clone();
        ws.state.ledger.drafts.clear();
        ws.state.ledger.link_drafts.clear();
        ws.state.ledger.renames.clear();
        let mut drafts = BTreeMap::new();
        let apps = ws
            .state
            .setup
            .agents
            .values()
            .map(|a| ws.status(a))
            .collect();
        let mut conflicts = Vec::new();
        for (path, text) in &self.edition.files {
            let disk = ws.disk(path)?;
            let expected = local.incoming_hashes.get(path);
            if disk.as_ref() != Some(text) {
                if let Some(draft) = local
                    .drafts
                    .get(path)
                    .filter(|d| d.text.as_ref() != Some(text))
                {
                    drafts.insert(path.clone(), draft.text.clone());
                }
                let changed = disk
                    .as_ref()
                    .is_some_and(|value| !value.is_empty() && expected != Some(&hash(value)));
                if (changed || drafts.contains_key(path)) && !overwrite.contains(path) {
                    conflicts.push(path.clone());
                }
            }
            ws.revise(path, Some(text.clone()), disk)?;
        }
        for app in &targets {
            let agent = ws
                .state
                .setup
                .agents
                .get_mut(app)
                .context("Choose a local app.")?;
            agent.enabled = true;
            agent.create_dirs = true;
        }
        let options = Options {
            targets,
            overwrite,
            ..Options::default()
        };
        let mut plan = ws.plan(options, false)?;
        ws.state.ledger = local;
        plan.token = fingerprint(&(
            &plan.token,
            &ws.state,
            self.id,
            self.source,
            &self.edition.revision,
        ))?;
        let incoming = Incoming {
            plan,
            name: self.edition.name,
            files: self.edition.files,
            apps,
            conflicts,
            drafts,
        };
        let receipt = confirm
            .map(|token| incoming.commit(ws, self.source, token, verify))
            .transpose()?;
        Ok((incoming, receipt))
    }
}

impl Incoming {
    pub(crate) fn commit(
        &self,
        ws: &mut Workspace,
        source: Option<&str>,
        token: &str,
        verify: impl FnOnce() -> Result<()>,
    ) -> Result<Receipt> {
        ensure!(
            self.plan.token == token && self.conflicts.is_empty(),
            "Review your local changes before continuing."
        );
        verify()?;
        let origins = &mut ws.state.ledger.cloud_origins;
        for path in self.files.keys() {
            if let Some(origin) = source {
                origins.insert(path.clone(), origin.to_owned());
            } else {
                origins.remove(path);
            }
        }
        ws.commit_review(self.plan.clone(), token, Some(&self.files))
    }
}

struct Request {
    id: String,
    name: String,
    channel: Channel,
    until: Instant,
}

struct Invitation {
    code: String,
    until: Instant,
    failed: u8,
}

#[derive(Default)]
struct Session {
    invitation: Option<Invitation>,
    request: Option<Request>,
    error: Option<String>,
    running: bool,
    joining: Option<Uuid>,
    approved: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub code: Option<String>,
    pub seconds: u64,
    pub request_id: Option<String>,
    pub requester: Option<String>,
    pub error: Option<String>,
    pub computers: Vec<Computer>,
}

#[derive(Clone)]
pub struct Hub {
    profile: Profile,
    session: Arc<Mutex<Session>>,
    device: Arc<Mutex<Option<Identity>>>,
}

impl Hub {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            session: Default::default(),
            device: Default::default(),
        }
    }

    fn session(&self) -> Result<MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| anyhow!(OFFLINE))
    }

    fn device(&self) -> Result<Identity> {
        let mut device = self.device.lock().map_err(|_| anyhow!(OFFLINE))?;
        if let Some(saved) = &*device {
            return Ok(saved.clone());
        }
        let key = identity(&self.profile)?;
        *device = Some(key.clone());
        Ok(key)
    }

    pub fn activity(&self) -> Result<Activity> {
        let computers = computers(&self.profile)?;
        let state = self.session()?;
        Ok(Activity {
            code: state.invitation.as_ref().map(|v| v.code.clone()),
            seconds: state.invitation.as_ref().map_or(0, |v| {
                v.until.saturating_duration_since(Instant::now()).as_secs()
            }),
            request_id: state.request.as_ref().map(|v| v.id.clone()),
            requester: state.request.as_ref().map(|v| v.name.clone()),
            error: state.error.clone(),
            computers,
        })
    }

    fn reload(&self) -> Result<()> {
        let approved = book(&self.profile)?
            .into_values()
            .filter(|p| p.sending)
            .map(|p| p.key)
            .collect::<Vec<_>>();
        self.session()?.approved = approved;
        Ok(())
    }

    pub fn resume(&self) -> Result<()> {
        self.reload()?;
        let enabled = !self.session()?.approved.is_empty();
        if enabled {
            self.listen()?;
        }
        Ok(())
    }

    pub fn invite(&self) -> Result<Activity> {
        ensure!(
            self.profile.path().exists(),
            "Start on this computer before inviting another one."
        );
        self.reload()?;
        self.device()?;
        let code = format!("{:06}", rand::random_range(0..1_000_000));
        {
            let mut state = self.session()?;
            state.error = None;
            state.request = None;
            state.invitation = Some(Invitation {
                code,
                until: Instant::now() + Duration::from_secs(INVITATION_SECONDS),
                failed: 0,
            });
        }
        if let Err(err) = self.listen() {
            self.session()?.invitation = None;
            return Err(err);
        }
        self.activity()
    }

    fn listen(&self) -> Result<()> {
        let identity = self.device()?;
        let mut state = self.session()?;
        if state.running {
            return Ok(());
        }
        let pairing = state.invitation.is_some();
        let server = Server::bind(identity, pairing).map_err(|e| anyhow!(e))?;
        state.running = true;
        let hub = self.clone();
        thread::spawn(move || {
            if let Err(error) = hub.serve(server, pairing) {
                if let Ok(mut state) = hub.session() {
                    state.running = false;
                    state.invitation = None;
                    state.error = Some(error.to_string());
                }
            }
        });
        Ok(())
    }

    fn serve(&self, mut server: Server, mut pairing: bool) -> Result<()> {
        loop {
            let (code, peers) = {
                let mut state = self.session()?;
                if state
                    .invitation
                    .as_ref()
                    .is_some_and(|v| v.until <= Instant::now())
                    || state
                        .request
                        .as_ref()
                        .is_some_and(|v| v.until <= Instant::now())
                {
                    state.invitation = None;
                    state.request = None;
                    state.error = Some(EXPIRED.into());
                }
                if Arc::strong_count(&self.session) == 1
                    || (state.invitation.is_none()
                        && state.request.is_none()
                        && state.approved.is_empty())
                {
                    state.running = false;
                    return Ok(());
                }
                (
                    state.invitation.as_ref().map(|v| v.code.clone()),
                    state.approved.clone(),
                )
            };
            if pairing != code.is_some() {
                pairing = code.is_some();
                server.set_pairing(pairing).map_err(|e| anyhow!(e))?;
            }
            match server.accept(code.as_deref(), &peers) {
                Ok(Some(mut channel)) if channel.is_pairing() => {
                    let Ok(Message::Request { name }) = wire_recv(&mut channel, 5) else {
                        continue;
                    };
                    if !valid_display(&name) {
                        continue;
                    }
                    let mut state = self.session()?;
                    if state
                        .invitation
                        .as_ref()
                        .is_none_or(|v| Some(&v.code) != code.as_ref() || v.until <= Instant::now())
                    {
                        continue;
                    }
                    state.invitation = None;
                    state.request = Some(Request {
                        id: Uuid::new_v4().to_string(),
                        name,
                        channel,
                        until: Instant::now() + Duration::from_secs(INVITATION_SECONDS),
                    });
                }
                Ok(Some(mut channel)) => {
                    let result = self.respond(&mut channel);
                    if result.is_err() {
                        continue;
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    let mut state = self.session()?;
                    if let Some(invite) = state
                        .invitation
                        .as_mut()
                        .filter(|v| Some(&v.code) == code.as_ref())
                    {
                        invite.failed += 1;
                        if invite.failed >= HANDSHAKE_LIMIT {
                            state.invitation = None;
                            state.error = Some("Too many failed attempts. Get a new code.".into());
                        }
                    }
                }
            }
        }
    }

    fn respond(&self, channel: &mut Channel) -> Result<()> {
        self.profile.ensure_active()?;
        let key = channel.peer_id();
        match wire_recv(channel, 5)? {
            Message::Check { verified } => {
                let reply = edit_book(&self.profile, |peers| {
                    let contact = peers
                        .values_mut()
                        .find(|c| c.sending && c.key == key)
                        .context(NOT_ALLOWED)?;
                    contact.last_contact = now();
                    if verified.as_ref() == Some(&contact.edition.revision) {
                        contact.verified = verified;
                        contact.checked = Some(now());
                        contact.state = CheckState::Verified;
                        Ok(Message::Current)
                    } else {
                        if contact.state == CheckState::Verified {
                            contact.state = CheckState::Recheck;
                        }
                        Ok(Message::Share {
                            edition: contact.edition.clone(),
                        })
                    }
                })?;
                wire_send(channel, &reply)
            }
            Message::Leave => {
                edit_book(&self.profile, |peers| {
                    peers.retain(|_, c| c.key != key);
                    Ok(())
                })?;
                self.reload()
            }
            _ => bail!(NOT_ALLOWED),
        }
    }

    pub fn cancel(&self) -> Result<()> {
        let request = {
            let mut state = self.session()?;
            state.invitation = None;
            state.joining = None;
            state.error = None;
            state.request.take()
        };
        if let Some(mut request) = request {
            let _ = wire_send(&mut request.channel, &Message::Decline);
        }
        Ok(())
    }

    pub fn approve(
        &self,
        request_id: &str,
        selected: &BTreeSet<String>,
        revision: &str,
    ) -> Result<()> {
        let edition = available(&self.profile, selected)?;
        ensure!(
            edition.revision == revision,
            "The content changed. Review it again."
        );
        let mut request = {
            let mut state = self.session()?;
            ensure!(
                state
                    .request
                    .as_ref()
                    .is_some_and(|r| r.id == request_id && r.until > Instant::now()),
                NOT_ALLOWED
            );
            let request = state.request.take().context(NOT_ALLOWED)?;
            state.approved.push(request.channel.peer_id());
            request
        };
        let result = edit_book(&self.profile, |peers| {
            let key = request.channel.peer_id();
            let old = peers.values().find(|c| c.key == key);
            ensure!(
                !old.is_some_and(|c| !c.sending),
                "That computer is already a publisher."
            );
            let id = old
                .map(|c| c.id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            wire_send(
                &mut request.channel,
                &Message::Share {
                    edition: edition.clone(),
                },
            )?;
            peers.insert(
                id.clone(),
                Contact {
                    id,
                    key,
                    name: request.name,
                    sending: true,
                    approved: edition.files.keys().cloned().collect(),
                    local_name: edition.name.clone(),
                    edition,
                    accepted: None,
                    verified: None,
                    state: CheckState::Waiting,
                    checked: None,
                    last_contact: now(),
                },
            );
            Ok(())
        });
        self.reload()?;
        result
    }

    pub fn request(&self, code: &str, name: &str) -> Result<String> {
        let id = Uuid::new_v4();
        self.session()?.joining = Some(id);
        let (key, edition) = ask(&self.device()?, code, name)?;
        let mut state = self.session()?;
        ensure!(state.joining == Some(id), NOT_ALLOWED);
        state.joining = None;
        store_incoming(&self.profile, key, edition, name)
    }

    pub fn disconnect(&self, id: &str) -> Result<()> {
        let peer = edit_book(&self.profile, |peers| peers.remove(id).context(NOT_ALLOWED))?;
        self.reload()?;
        if !peer.sending {
            let hub = self.clone();
            thread::spawn(move || {
                if let Ok(key) = hub.device() {
                    if let Ok(mut channel) = key.connect(&peer.key) {
                        let _ = wire_send(&mut channel, &Message::Leave);
                    }
                }
            });
        }
        Ok(())
    }

    pub fn refresh(&self, id: &str) -> Result<()> {
        let peer = book(&self.profile)?
            .remove(id)
            .filter(|c| !c.sending)
            .context(NOT_ALLOWED)?;
        let mut channel = self
            .device()?
            .connect(&peer.key)
            .map_err(|_| anyhow!(OFFLINE))?;
        let mut verified = None;
        if let Ok(ws) = self.profile.inspect_state() {
            let matches = peer
                .edition
                .files
                .iter()
                .all(|(path, value)| ws.disk(path).ok().flatten().as_ref() == Some(value));
            let managed = ws
                .state
                .setup
                .agents
                .values()
                .filter(|a| a.enabled && ws.state.ledger.outputs.contains_key(&a.id))
                .collect::<Vec<_>>();
            if matches
                && peer.accepted == peer.verified
                && !managed.is_empty()
                && managed.iter().all(|a| {
                    ws.status(a).verified
                        && ws
                            .preview(&a.id, &ws.state.setup.host, false)
                            .is_ok_and(|v| v.text == ws.state.ledger.outputs[&a.id].text)
                })
            {
                verified.clone_from(&peer.verified);
            }
        }
        wire_send(
            &mut channel,
            &Message::Check {
                verified: verified.clone(),
            },
        )?;
        let reply = wire_recv(&mut channel, 15)?;
        edit_book(&self.profile, |peers| {
            let contact = peers
                .get_mut(id)
                .filter(|c| c.key == peer.key && !c.sending)
                .context(NOT_ALLOWED)?;
            match reply {
                Message::Current if verified.as_ref() == Some(&contact.edition.revision) => {
                    contact.state = CheckState::Verified;
                    contact.checked = Some(now());
                }
                Message::Share { edition } => {
                    edition.validate()?;
                    ensure!(
                        edition.files.keys().eq(contact.approved.iter()),
                        "The file list changed. Ask for a new invitation."
                    );
                    contact.state = if contact.verified.as_ref() == Some(&edition.revision)
                        && contact.accepted == contact.verified
                    {
                        CheckState::Recheck
                    } else {
                        CheckState::Waiting
                    };
                    contact.edition = edition;
                }
                _ => bail!(NOT_ALLOWED),
            }
            contact.last_contact = now();
            Ok(())
        })
    }
}
