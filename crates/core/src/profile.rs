use crate::storage::*;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::{self, File},
    path::{Path, PathBuf},
};

pub const SHARED: &str = "shared/core.md";
pub const POLICY: &str = "shared/coding-memory/instructions.md";
pub const LOCAL_APP_ID: &str = "ai.overseed.sops";

#[derive(Clone, Debug)]
pub struct Profile {
    pub(crate) base: PathBuf,
    pub data: PathBuf,
    pub home: PathBuf,
    pub disposable: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub output: PathBuf,
    pub skills: Option<PathBuf>,
    pub create_dirs: bool,
    pub enabled: bool,
    pub builtin: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub root: PathBuf,
    pub name: String,
    pub host: String,
    pub external: bool,
    pub agents: BTreeMap<String, Agent>,
    pub read_only: Option<String>,
    pub manifest: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub base: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Output {
    pub path: PathBuf,
    pub text: String,
    pub revision: String,
    pub at: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Rename {
    pub original: String,
    pub edits: BTreeMap<String, Draft>,
    pub links: Option<BTreeSet<String>>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct DraftMove {
    pub id: String,
    pub from: String,
    pub to: String,
    pub before: BTreeMap<String, Draft>,
    pub versions: [String; 2],
}

impl DraftMove {
    pub fn touches(&self, id: &str) -> bool {
        self.from == id || self.to == id
    }
}

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Ledger {
    pub last_move: Option<DraftMove>,
    pub drafts: BTreeMap<String, Draft>,
    pub outputs: BTreeMap<String, Output>,
    pub pending_push: Option<String>,
    pub links: BTreeMap<String, BTreeSet<String>>,
    pub renames: BTreeMap<String, Rename>,
    pub link_drafts: BTreeMap<String, BTreeSet<String>>,
    pub copies: BTreeMap<PathBuf, String>,
    pub last_revision: Option<String>,
    pub received: BTreeSet<String>,
    pub cloud_origins: BTreeMap<String, String>,
    pub incoming_hashes: BTreeMap<String, String>,
    pub(crate) automatic_sync: Option<crate::cloud::automatic::Tracking>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub setup: Setup,
    pub ledger: Ledger,
}

pub struct Workspace {
    pub profile: Profile,
    pub state: State,
    _lock: Option<File>,
}

#[derive(Deserialize)]
struct Manifest {
    agents: BTreeMap<String, Definition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    output: String,
    skills_dir: Option<String>,
    #[serde(default)]
    create_dirs: bool,
    #[serde(default)]
    hermes_pointer: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInspection {
    pub setup: Setup,
    pub hosts: Vec<String>,
    pub existing: Vec<String>,
    pub shared: String,
    pub fingerprint: String,
    pub returning: bool,
}

pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "PC"
    } else {
        "Linux computer"
    }
}

pub fn device_name() -> String {
    hostname::get()
        .ok()
        .and_then(|v| v.into_string().ok())
        .and_then(|v| v.split('.').next().map(str::to_owned))
        .filter(|n| valid_display(n))
        .unwrap_or_else(|| format!("My {}", platform_name()))
}

pub fn valid_display(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " .’'()_-".contains(c))
}

pub fn slug(name: &str) -> String {
    let slug = name
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if safe_name(&slug) {
        slug
    } else {
        "local".to_owned()
    }
}

pub fn agent_name(id: &str) -> &str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "pi" => "Pi",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        "hermes" => "Hermes",
        _ => id,
    }
}

fn builtins(home: &Path) -> BTreeMap<String, Agent> {
    [
        ("codex", ".codex/AGENTS.md", Some(".codex/skills")),
        ("claude", ".claude/CLAUDE.md", Some(".claude/skills")),
        ("pi", ".pi/agent/AGENTS.md", Some(".pi/agent/skills")),
        ("opencode", ".config/opencode/AGENTS.md", None),
        (
            "antigravity",
            ".gemini/AGENTS.md",
            Some(".gemini/config/skills"),
        ),
        ("hermes", ".hermes/GLOBAL.md", Some(".hermes/skills")),
    ]
    .into_iter()
    .map(|(id, output, skills)| {
        (
            id.to_owned(),
            Agent {
                id: id.to_owned(),
                name: agent_name(id).to_owned(),
                output: home.join(output),
                skills: skills.map(|v| home.join(v)),
                create_dirs: false,
                enabled: false,
                builtin: true,
            },
        )
    })
    .collect()
}

fn manifest_agents(home: &Path, raw: &str) -> Result<BTreeMap<String, Agent>> {
    let manifest: Manifest = toml::from_str(raw)
        .map_err(|_| anyhow::anyhow!("This agents.toml uses an invalid or unsupported format."))?;
    ensure!(
        !manifest.agents.is_empty(),
        "No apps are defined in agents.toml."
    );
    let defaults = builtins(home);
    let mut agents = BTreeMap::new();
    for (id, spec) in manifest.agents {
        validate_name(&id)?;
        let mut agent = defaults.get(&id).cloned().context(
            "This setup includes an unrecognized app. Select its local file separately.",
        )?;
        ensure!(spec.output.strip_prefix("~/").map(|v| home.join(v)) == Some(agent.output.clone()),
            "A setup path differs from the supported app location. Connect the local file explicitly.");
        if let Some(skills) = &spec.skills_dir {
            ensure!(
                skills.strip_prefix("~/").map(|v| home.join(v)) == agent.skills,
                "A skills path needs manual confirmation."
            );
        } else {
            agent.skills = None;
        }
        ensure!(
            !spec.hermes_pointer || id == "hermes",
            "An app requests an unsupported setup action."
        );
        agent.create_dirs = spec.create_dirs;
        agents.insert(id, agent);
    }
    Ok(agents)
}

pub fn hosts(root: &Path, current: &str) -> Result<Vec<String>> {
    let mut result = vec![current.to_string()];
    let path = checked(root, "hosts")?;
    if path.is_dir() {
        for entry in fs::read_dir(&path)?.take(256).flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.file_type()?.is_dir() && name != current && safe_name(&name) {
                result.push(name);
            }
        }
        result[1..].sort();
    }
    Ok(result)
}

impl Profile {
    pub fn discover() -> Result<Self> {
        if let Some(dir) = env::var_os("SOPS_PROFILE") {
            return Self::isolated(PathBuf::from(dir));
        }
        ensure!(
            !cfg!(feature = "disposable-test"),
            "Set SOPS_PROFILE to an isolated test folder before running a disposable build."
        );
        Self::selected(
            dirs::data_local_dir()
                .context("Local app data is unavailable.")?
                .join(LOCAL_APP_ID),
            dirs::home_dir().context("Home folder is unavailable.")?,
            false,
        )
    }

    pub fn isolated(root: PathBuf) -> Result<Self> {
        ensure!(
            root.is_absolute(),
            "SOPS_PROFILE must be an absolute folder."
        );
        check_path(&root)?;
        Self::selected(root.join("data"), root.join("home"), true)
    }

    fn selected(base: PathBuf, home: PathBuf, disposable: bool) -> Result<Self> {
        let selection: Option<String> = json(&base.join("active.json"))?;
        let data = match selection.as_deref() {
            None | Some("local") => base.clone(),
            Some(id) => {
                ensure!(
                    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
                    "The saved setup location is invalid."
                );
                checked(&base, &format!("setups/{id}"))?
            }
        };
        Ok(Self {
            base,
            data,
            home,
            disposable,
        })
    }

    fn at(&self, root: Option<&Path>) -> Self {
        let mut next = self.clone();
        next.data = if let Some(path) = root {
            let key = hash(location_key(path));
            self.base.join("setups").join(key)
        } else {
            self.base.clone()
        };
        next
    }

    pub fn ensure_active(&self) -> Result<()> {
        let active = Self::selected(self.base.clone(), self.home.clone(), self.disposable)?;
        ensure!(
            self.data == active.data,
            "Another window switched setups. Reopen SOPs before continuing."
        );
        Ok(())
    }

    fn guard(&self) -> Result<File> {
        let guard = lock(&self.base)?;
        self.ensure_active()?;
        Ok(guard)
    }

    pub fn path(&self) -> PathBuf {
        self.data.join("state.json")
    }

    pub fn inspect(
        &self,
        root: Option<&Path>,
        name: &str,
        requested_host: Option<&str>,
    ) -> Result<SetupInspection> {
        ensure!(
            valid_display(name),
            "Choose a computer name with 1–64 letters, numbers or spaces."
        );
        let external = root.is_some();
        let target = self.at(root);
        let root = root
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.base.join("workspace"));
        check_path(&root)?;
        if external {
            ensure!(
                root.is_dir() && !within(&root, &self.base) && !within(&self.base, &root),
                "Choose an existing setup folder outside SOPs data."
            );
        }
        let host = requested_host
            .map(str::to_owned)
            .unwrap_or_else(|| slug(name));
        validate_name(&host)?;
        let shared = read(&checked(&root, SHARED)?)?;
        ensure!(
            !external || shared.is_some(),
            "This folder needs shared/core.md. Choose the folder that contains shared."
        );
        let raw = read(&checked(&root, "agents.toml")?)?;
        let (agents, read_only) = match raw.as_deref().map(|text| manifest_agents(&self.home, text))
        {
            Some(Ok(agents)) => (agents, None),
            Some(Err(err)) => (builtins(&self.home), Some(err.to_string())),
            None => (builtins(&self.home), None),
        };
        let mut setup = Setup {
            root,
            name: name.trim().to_string(),
            host,
            external,
            agents,
            read_only,
            manifest: raw.map(hash),
        };
        let returning = target.path().try_exists()?;
        if returning {
            let saved = target.load(false)?.state.setup;
            ensure!(
                same_location(&saved.root, &setup.root),
                "This setup belongs to a different folder."
            );
            setup = saved;
        }
        let existing = setup
            .agents
            .values()
            .filter(|a| a.output.exists())
            .map(|a| a.id.clone())
            .collect::<Vec<_>>();
        let hosts = hosts(&setup.root, &setup.host)?;
        let fingerprint = fingerprint(&(&setup, &shared, &existing, &hosts, returning))?;
        Ok(SetupInspection {
            setup,
            hosts,
            existing,
            shared: shared.unwrap_or_default(),
            fingerprint,
            returning,
        })
    }

    pub fn start(
        &self,
        root: Option<&Path>,
        name: &str,
        host: Option<&str>,
        confirmation: Option<&str>,
    ) -> Result<Workspace> {
        let guard = self.guard()?;
        ensure!(
            !self.path().try_exists()?,
            "This computer is already set up. Return to the editor."
        );
        let inspection = self.inspect(root, name, host)?;
        ensure!(
            root.is_none() || confirmation == Some(&inspection.fingerprint),
            "The folder changed. Review this setup again."
        );
        self.activate(inspection, guard)
    }

    pub fn switch(
        &self,
        root: Option<&Path>,
        name: &str,
        host: Option<&str>,
        confirmation: &str,
    ) -> Result<Workspace> {
        let guard = self.guard()?;
        ensure!(self.path().try_exists()?, "Set up this computer first.");
        let inspection = self.inspect(root, name, host)?;
        ensure!(
            confirmation == inspection.fingerprint,
            "The folder changed. Review this setup again."
        );
        self.activate(inspection, guard)
    }

    fn activate(&self, inspection: SetupInspection, guard: File) -> Result<Workspace> {
        let target = self.at(inspection
            .setup
            .external
            .then_some(inspection.setup.root.as_path()));
        if inspection.returning {
            let mut ws = target.load(false)?;
            ws._lock = Some(guard);
            target.select()?;
            return Ok(ws);
        }
        let state = State {
            setup: inspection.setup,
            ledger: Ledger::default(),
        };
        let ws = Workspace {
            profile: target,
            state,
            _lock: Some(guard),
        };
        ws.save()?;
        ws.profile.select()?;
        Ok(ws)
    }

    fn select(&self) -> Result<()> {
        let id = if self.data == self.base {
            "local"
        } else {
            self.data
                .file_name()
                .and_then(|v| v.to_str())
                .context("The setup name is unavailable.")?
        };
        write_json(&self.base.join("active.json"), &id)
    }

    pub(crate) fn for_incoming(&self, name: &str) -> Result<Workspace> {
        let guard = self.guard()?;
        if self.path().exists() {
            let mut ws = self.load(false)?;
            ws._lock = Some(guard);
            return Ok(ws);
        }
        let state = State {
            setup: self.inspect(None, name, None)?.setup,
            ledger: Ledger::default(),
        };
        Ok(Workspace {
            profile: self.clone(),
            state,
            _lock: Some(guard),
        })
    }

    pub fn open(&self) -> Result<Workspace> {
        self.load(true)
    }

    pub fn inspect_state(&self) -> Result<Workspace> {
        self.load(false)
    }

    fn load(&self, exclusive: bool) -> Result<Workspace> {
        let guard = if exclusive { Some(self.guard()?) } else { None };
        let mut state: State =
            json(&self.path())?.context("Open SOPs to set up this computer first.")?;
        let root = &state.setup.root;
        check_path(root)?;
        if state.setup.external {
            if !root.is_dir() {
                state.setup.read_only =
                    Some("The setup folder is unavailable. Reconnect it to apply changes.".into());
            } else if read(&checked(root, "agents.toml")?)?.map(hash) != state.setup.manifest {
                state.setup.read_only = Some(
                    "The app list in agents.toml changed. Check the folder before applying.".into(),
                );
            }
        }
        Ok(Workspace {
            profile: self.clone(),
            state,
            _lock: guard,
        })
    }
}

impl Workspace {
    pub(crate) fn preview_workspace(&self) -> Workspace {
        Workspace {
            profile: self.profile.clone(),
            state: self.state.clone(),
            _lock: None,
        }
    }

    pub fn require_lock(&self) -> Result<()> {
        ensure!(self._lock.is_some(), "This view is read-only.");
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        self.require_lock()?;
        write_json(&self.profile.path(), &self.state)?;
        let _ = self.clean_draft_media();
        Ok(())
    }

    pub fn writable(&self) -> Result<()> {
        if let Some(reason) = self.state.setup.read_only.as_ref() {
            anyhow::bail!("{reason}");
        }
        Ok(())
    }

    pub fn agent(&self, id: &str) -> Result<&Agent> {
        self.state
            .setup
            .agents
            .get(id)
            .context("Choose a connected app.")
    }

    pub fn set_agent(&mut self, mut agent: Agent) -> Result<()> {
        self.writable()?;
        validate_name(&agent.id)?;
        ensure!(
            valid_display(&agent.name),
            "Choose a shorter app name without special characters."
        );
        let current = self.state.setup.agents.get(&agent.id);
        agent.builtin = current.is_some_and(|a| a.builtin);
        if let Some(old) = current {
            if !agent.enabled
                && old.output == agent.output
                && old.skills == agent.skills
                && old.name == agent.name
            {
                self.state.setup.agents.insert(agent.id.clone(), agent);
                return self.save();
            }
            if old.skills != agent.skills {
                self.ensure_unlinked(old)?;
            }
        }
        if let Some(old) = current.filter(|v| v.builtin) {
            ensure!(
                old.output == agent.output && old.skills == agent.skills && old.name == agent.name,
                "Built-in app locations cannot be changed. Connect another file instead."
            );
        }
        ensure!(
            agent
                .output
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("md")),
            "Choose a Markdown instruction file."
        );
        let custom_skills = agent.skills.as_ref().filter(|_| !agent.builtin);
        for path in std::iter::once(&agent.output).chain(custom_skills) {
            check_path(path)?;
            ensure!(
                !within(path, &self.profile.base)
                    && !within(path, &self.state.setup.root)
                    && !within(&self.profile.base, path)
                    && !within(&self.state.setup.root, path),
                "Agent files must be outside the setup and backup folders."
            );
            ensure!(
                !self.profile.disposable || path.starts_with(&self.profile.home),
                "Use a file inside this disposable home."
            );
            for other in self
                .state
                .setup
                .agents
                .values()
                .filter(|a| a.id != agent.id)
            {
                ensure!(
                    !within(path, &other.output)
                        && !within(&other.output, path)
                        && !other
                            .skills
                            .as_ref()
                            .is_some_and(|s| within(s, path) || within(path, s)),
                    "Another app already uses this location."
                );
            }
        }
        ensure!(
            !agent
                .skills
                .as_ref()
                .is_some_and(|s| within(&agent.output, s) || within(s, &agent.output)),
            "Use separate locations for instructions and skills."
        );
        self.state.setup.agents.insert(agent.id.clone(), agent);
        self.save()
    }

    fn ensure_unlinked(&self, agent: &Agent) -> Result<()> {
        let ledger = &self.state.ledger;
        ensure!(
            !ledger
                .links
                .values()
                .chain(ledger.link_drafts.values())
                .any(|links| links.contains(&agent.id))
                && !agent
                    .skills
                    .as_ref()
                    .is_some_and(|dir| ledger.copies.keys().any(|path| within(path, dir))),
            "Unlink this app’s skills and apply those changes before changing its folder."
        );
        Ok(())
    }

    pub fn remove_agent(&mut self, id: &str) -> Result<()> {
        self.writable()?;
        ensure!(
            !self.agent(id)?.builtin,
            "Turn off a built-in app to stop managing it."
        );
        self.ensure_unlinked(self.agent(id)?)?;
        self.state.setup.agents.remove(id);
        self.state.ledger.outputs.remove(id);
        self.save()
    }
}
