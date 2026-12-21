use crate::{
    documents::{likely_sensitive, skill_id, supported_asset, valid_source},
    media,
    profile::{slug, Agent, Rename, Workspace},
    skill_state::{entry_path, DISABLED, ENABLED},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

pub(crate) const SKILL_ENTRY_LIMIT: usize = 512;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub files: Vec<String>,
    pub apps: BTreeSet<String>,
    pub applied_apps: BTreeSet<String>,
    pub available_apps: BTreeSet<String>,
    pub edited: bool,
    pub disabled: bool,
    pub saved: bool,
    pub rename_origin: Option<String>,
    pub removed: bool,
    pub copies: Vec<CopyInfo>,
    pub shared: bool,
}

#[derive(Serialize)]
pub struct CopyInfo {
    pub app: Option<String>,
    pub location: String,
    pub path: PathBuf,
    pub status: CopyStatus,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub enum CopyStatus {
    #[serde(rename = "Shared link")]
    SharedLink,
    #[serde(rename = "Linked or unavailable")]
    Unavailable,
    #[serde(rename = "Missing SKILL.md")]
    MissingFile,
    #[serde(rename = "Managed copy")]
    Managed,
    #[serde(rename = "Changed outside SOPs")]
    Changed,
    #[serde(rename = "Local copy")]
    LocalCopy,
    #[serde(rename = "Local only")]
    LocalOnly,
    Planned,
    Missing,
}

struct SkillLocation<'a> {
    agent: Option<&'a Agent>,
    name: String,
    folder: PathBuf,
}

#[derive(Serialize)]
pub struct SkillComparison {
    pub files: BTreeSet<String>,
    pub local: Option<String>,
    pub shared: Option<String>,
}

pub fn skill_path(id: &str) -> String {
    format!("shared/skills/{id}/SKILL.md")
}

fn folders(path: &Path) -> Result<Vec<String>> {
    if !path.is_dir() || check_path(path).is_err() {
        return Ok(vec![]);
    }
    let mut result = Vec::new();
    for entry in fs::read_dir(path)?.take(1000).flatten() {
        let id = entry.file_name().to_string_lossy().to_string();
        let kind = entry.file_type()?;
        if safe_name(&id) && (kind.is_symlink() || (kind.is_dir() && !empty_folder(&entry.path())))
        {
            result.push(id);
        }
    }
    Ok(result)
}

fn empty_folder(path: &Path) -> bool {
    check_path(path).is_ok()
        && WalkDir::new(path)
            .min_depth(1)
            .follow_links(false)
            .into_iter()
            .take(SKILL_ENTRY_LIMIT + 1)
            .enumerate()
            .all(|(index, entry)| {
                index < SKILL_ENTRY_LIMIT && entry.is_ok_and(|file| file.file_type().is_dir())
            })
}

fn assets(folder: &Path, strict: bool, library: bool) -> Result<Vec<String>> {
    check_path(folder)?;
    let mut result = Vec::new();
    let mut names = BTreeSet::new();
    if folder.exists() {
        for (index, entry) in WalkDir::new(folder)
            .min_depth(1)
            .follow_links(false)
            .into_iter()
            .enumerate()
        {
            ensure!(
                index < SKILL_ENTRY_LIMIT,
                "Choose a skill with 512 files and folders or fewer."
            );
            let entry = entry.context("An item in this skill could not be read.")?;
            let relative = entry.path().strip_prefix(folder)?;
            let id = relative
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            if strict {
                ensure!(
                    names.insert(id.to_ascii_lowercase()),
                    "Two files or folders have the same name on some computers."
                );
            }
            if entry.file_type().is_dir() {
                continue;
            }
            if entry.file_type().is_file()
                && matches!(
                    entry.file_name().to_str(),
                    Some(".DS_Store" | "Thumbs.db" | "desktop.ini")
                )
            {
                continue;
            }
            if library && id == DISABLED && entry.file_type().is_file() {
                entry_path(folder)?;
                result.push(ENABLED.to_owned());
                continue;
            }
            let safe = entry.file_type().is_file()
                && validate_relative(&id).is_ok()
                && supported_asset(&id);
            if strict {
                ensure!(safe, "The skill contains a link or unsupported file ({id}). Choose a folder with supported files.");
            }
            if safe {
                result.push(id);
            }
        }
    }
    result.sort();
    Ok(result)
}

fn metadata(id: &str, body: &str) -> (String, String) {
    let normalized = body.replace("\r\n", "\n");
    let fields = normalized
        .strip_prefix("---\n")
        .and_then(|v| v.split_once("\n---"))
        .and_then(|(v, _)| serde_yaml::from_str::<serde_yaml::Value>(v).ok());
    let description = fields
        .as_ref()
        .and_then(|v| v.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let title = normalized
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::to_string)
        .unwrap_or_else(|| id.replace('-', " "));
    (title, description.trim().to_string())
}

pub struct SkillBundle {
    id: String,
    files: BTreeMap<String, String>,
    media: BTreeMap<String, Vec<u8>>,
}

impl SkillBundle {
    pub fn from_folder(title: &str, folder: &Path) -> Result<Self> {
        let id = skill_name(title)?;
        check_path(folder)?;
        ensure!(folder.is_dir(), "Choose a folder with SKILL.md.");
        let mut bundle = Self {
            id,
            files: BTreeMap::new(),
            media: BTreeMap::new(),
        };
        let mut total = 0;
        for file in assets(folder, true, false)? {
            let path = checked(folder, &file)?;
            let source = format!("shared/skills/{}/{file}", bundle.id);
            ensure!(valid_source(&source), "Choose a shorter path for {file}.");
            let content = if media::is_media(&path) {
                let data = media::bytes(&path)?.context("An asset disappeared during import.")?;
                total += data.len();
                let summary = media::summary(&data);
                bundle.media.insert(summary.clone(), data);
                summary
            } else {
                let text = read(&path)?.context("A file disappeared during import.")?;
                total += text.len();
                text
            };
            ensure!(total <= 40 * 1024 * 1024, "Choose a skill up to 40 MB.");
            bundle.files.insert(source, content);
        }
        ensure!(
            bundle.files.contains_key(&skill_path(&bundle.id)),
            "Choose a folder with SKILL.md."
        );
        Ok(bundle)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn store_media(&self, ws: &Workspace) -> Result<()> {
        ws.require_lock()?;
        let root = ws.draft_media();
        for (reference, data) in &self.media {
            media::store(&root, reference, data)?;
        }
        Ok(())
    }

    pub(crate) fn stage(&self, ws: &mut Workspace) -> Result<()> {
        ws.writable()?;
        ensure!(
            ws.available_skill_name(&self.id)?,
            "That name is already in use. Choose a different name."
        );
        for (path, text) in &self.files {
            ws.revise(path, Some(text.clone()), None)?;
        }
        Ok(())
    }
}

fn skill_name(title: &str) -> Result<String> {
    ensure!(
        !title.trim().is_empty() && !title.contains(['\r', '\n']),
        "Choose a short skill name."
    );
    Ok(slug(title))
}

impl Workspace {
    pub fn applied_skill_files(&self) -> Result<Vec<String>> {
        let root = self.state.setup.root.join("shared/skills");
        let mut files = Vec::new();
        for id in folders(&root)? {
            let Ok(names) = assets(&root.join(&id), false, true) else {
                continue;
            };
            if names.iter().any(|name| name == "SKILL.md") {
                files.extend(
                    names
                        .into_iter()
                        .map(|name| format!("shared/skills/{id}/{name}")),
                );
            }
        }
        files.sort();
        Ok(files)
    }

    pub fn link_targets(&self, id: &str) -> BTreeSet<String> {
        self.state
            .ledger
            .link_drafts
            .get(id)
            .or_else(|| self.state.ledger.links.get(id))
            .cloned()
            .unwrap_or_default()
    }

    pub fn skill_files(&self, id: &str, strict: bool) -> Result<Vec<String>> {
        validate_name(id)?;
        let prefix = format!("shared/skills/{id}/");
        let dir = self.state.setup.root.join(prefix.trim_end_matches('/'));
        let mut files: BTreeSet<String> = assets(&dir, strict, true)?
            .into_iter()
            .map(|v| format!("{prefix}{v}"))
            .collect();
        for (path, draft) in &self.state.ledger.drafts {
            if path.starts_with(&prefix) {
                if draft.text.is_some() {
                    files.insert(path.clone());
                } else {
                    files.remove(path);
                }
            }
        }
        Ok(files.into_iter().collect())
    }

    pub(crate) fn has_shared_link(&self, agent: &Agent, id: &str) -> bool {
        let Some(folder) = &agent.skills else {
            return false;
        };
        let link = folder.join(id);
        if !link.is_symlink() || check_path(folder).is_err() {
            return false;
        }
        let shared = self.state.setup.root.join("shared/skills").join(id);
        let Ok(file) = entry_path(&shared) else {
            return false;
        };
        if !file.is_file() {
            return false;
        }
        matches!(
            (fs::canonicalize(link), fs::canonicalize(shared)),
            (Ok(target), Ok(source)) if target == source
        )
    }

    fn ensure_separate_copy(&self, agent: &Agent, id: &str) -> Result<()> {
        ensure!(
            !self.has_shared_link(agent, id),
            "{} already reads {id} directly. Open availability and clear the duplicate selection.",
            agent.name
        );
        Ok(())
    }

    fn managed_copy_status(&self, file: &Path) -> Option<CopyStatus> {
        let recorded = self.state.ledger.copies.get(file)?;
        let matches = read(file)
            .ok()
            .flatten()
            .is_some_and(|text| hash(text) == *recorded);
        Some(if matches {
            CopyStatus::Managed
        } else {
            CopyStatus::Changed
        })
    }

    pub(crate) fn skill_matches_agent(&self, agent: &Agent, id: &str) -> bool {
        if self.skill_disabled(id).unwrap_or(true) {
            return false;
        }
        self.link_targets(id).contains(&agent.id)
            || self.has_shared_link(agent, id)
            || agent.skills.as_ref().is_some_and(|folder| {
                self.managed_copy_status(&folder.join(id).join("SKILL.md"))
                    == Some(CopyStatus::Managed)
            })
    }

    pub(crate) fn applied_skill_status(&self, agent: &Agent, id: &str) -> Option<CopyStatus> {
        let folder = agent.skills.as_ref()?;
        let path = folder.join(id);
        let vacant = match fs::symlink_metadata(&path) {
            Ok(entry) => entry.is_dir() && empty_folder(&path),
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        };
        if vacant {
            return (agent.enabled
                && check_path(&path).is_ok()
                && (agent.create_dirs || folder.is_dir()))
            .then_some(CopyStatus::Missing);
        }
        let location = SkillLocation {
            agent: Some(agent),
            name: agent.name.clone(),
            folder: folder.clone(),
        };
        Some(self.inspect_copy(&location, id, true).status)
    }

    fn inspect_copy(&self, location: &SkillLocation<'_>, id: &str, shared: bool) -> CopyInfo {
        let path = location.folder.join(id);
        let file = path.join(ENABLED);
        let status = if location
            .agent
            .is_some_and(|agent| self.has_shared_link(agent, id))
        {
            CopyStatus::SharedLink
        } else if path.is_symlink() || check_path(&file).is_err() {
            CopyStatus::Unavailable
        } else if let Ok(entry) = entry_path(&path) {
            if !entry.is_file() {
                CopyStatus::MissingFile
            } else if let Some(status) = self.managed_copy_status(&entry) {
                status
            } else if shared {
                CopyStatus::LocalCopy
            } else {
                CopyStatus::LocalOnly
            }
        } else {
            CopyStatus::Unavailable
        };
        CopyInfo {
            app: location.agent.map(|a| a.id.clone()),
            location: location.name.clone(),
            path,
            status,
        }
    }

    fn skill_locations(&self) -> Vec<SkillLocation<'_>> {
        let setup = &self.state.setup;
        let mut locations = vec![SkillLocation {
            agent: None,
            name: "This computer".to_owned(),
            folder: setup.root.join("hosts").join(&setup.host).join("skills"),
        }];
        for agent in setup.agents.values() {
            if let Some(folder) = &agent.skills {
                locations.push(SkillLocation {
                    agent: Some(agent),
                    name: agent.name.clone(),
                    folder: folder.clone(),
                });
                locations.push(SkillLocation {
                    agent: None,
                    name: format!("{} built-in", agent.name),
                    folder: folder.join(".system"),
                });
            }
        }
        locations
    }

    pub fn compare_skill(&self, id: &str, path: &Path, file: &str) -> Result<SkillComparison> {
        validate_name(id)?;
        let local_root = self
            .skill_locations()
            .into_iter()
            .map(|location| location.folder.join(id))
            .find(|folder| folder == path)
            .context("Choose a known local skill.")?;
        let mut files = assets(&local_root, false, true)?
            .into_iter()
            .collect::<BTreeSet<_>>();
        let prefix = format!("shared/skills/{id}/");
        files.extend(
            self.skill_files(id, false)?
                .into_iter()
                .filter_map(|path| path.strip_prefix(&prefix).map(str::to_string)),
        );
        ensure!(files.contains(file), "Choose a file from this skill.");
        let local = if file == ENABLED {
            read(&entry_path(&local_root)?)?
        } else {
            read(&checked(&local_root, file)?)?
        };
        let shared = self.content(&format!("{prefix}{file}"))?;
        ensure!(
            ![&local, &shared]
                .into_iter()
                .filter_map(|v| v.as_deref())
                .any(likely_sensitive),
            "This file may contain a credential. Inspect it outside SOPs."
        );
        Ok(SkillComparison {
            files,
            local,
            shared,
        })
    }

    pub fn skills(&self) -> Result<Vec<Skill>> {
        let setup = &self.state.setup;
        let ledger = &self.state.ledger;
        let root = setup.root.join("shared/skills");
        let mut names: BTreeSet<String> = folders(&root)?.into_iter().collect();
        names.extend(
            ledger
                .drafts
                .keys()
                .filter_map(|v| skill_id(v).map(str::to_string)),
        );
        names.extend(ledger.links.keys().cloned());
        let mut copies = BTreeMap::<String, Vec<CopyInfo>>::new();
        for location in self.skill_locations() {
            for id in folders(&location.folder).unwrap_or_default() {
                let copy = self.inspect_copy(&location, &id, names.contains(&id));
                copies.entry(id).or_default().push(copy);
            }
        }
        names.extend(copies.keys().cloned());
        let mut skills = Vec::new();
        for id in names {
            let key = skill_path(&id);
            let entry = self.source_path(&key).ok();
            let disk = entry.as_ref().and_then(|path| read(path).ok().flatten());
            let text = ledger
                .drafts
                .get(&key)
                .map_or(disk.as_deref(), |draft| draft.text.as_deref());
            let (name, description) = metadata(&id, text.unwrap_or(""));
            let removed = ledger.drafts.get(&key).is_some_and(|d| d.text.is_none());
            let shared = text.is_some() || removed;
            let edited = ledger.drafts.keys().any(|p| skill_id(p) == Some(&id))
                || ledger.link_drafts.contains_key(&id);
            let mut local = copies.remove(&id).unwrap_or_default();
            let apps = self.link_targets(&id);
            let applied_apps = ledger.links.get(&id).cloned().unwrap_or_default();
            let disabled = entry.is_some_and(|path| path.ends_with(DISABLED));
            let saved = disk.is_some();
            let available_apps = local
                .iter()
                .filter(|copy| match copy.status {
                    CopyStatus::SharedLink => !disabled,
                    CopyStatus::Managed => copy.path.join(ENABLED).is_file(),
                    _ => false,
                })
                .filter_map(|copy| copy.app.clone())
                .collect();
            for app in &apps {
                let agent = self.agent(app)?;
                if let Some(path) = agent.skills.as_ref().map(|dir| dir.join(&id)) {
                    if !local.iter().any(|c| c.path == path) {
                        local.push(CopyInfo {
                            app: Some(app.clone()),
                            location: agent.name.clone(),
                            path,
                            status: if !applied_apps.contains(app) {
                                CopyStatus::Planned
                            } else {
                                CopyStatus::Missing
                            },
                        });
                    }
                }
            }
            let path = root.join(&id);
            let files = if shared {
                self.skill_files(&id, false).unwrap_or_default()
            } else {
                vec![]
            };
            skills.push(Skill {
                path,
                name,
                description,
                files,
                apps,
                applied_apps,
                available_apps,
                edited,
                disabled,
                saved,
                rename_origin: self.rename_original(&id).map(str::to_string),
                removed,
                copies: local,
                shared,
                id,
            });
        }
        skills.sort_by_key(|item| (!item.shared, item.name.to_lowercase()));
        Ok(skills)
    }

    pub fn set_links(&mut self, id: &str, apps: BTreeSet<String>) -> Result<()> {
        self.stage_links(id, apps)?;
        self.save()
    }

    pub(crate) fn stage_links(&mut self, id: &str, apps: BTreeSet<String>) -> Result<()> {
        self.writable()?;
        ensure!(
            self.content(&skill_path(id))?.is_some(),
            "Create this skill before linking it."
        );
        ensure!(
            !self.skill_disabled(id)? || apps == self.link_targets(id),
            "Enable this skill before changing its agents."
        );
        for app in &apps {
            let agent = self.agent(app)?;
            ensure!(
                agent.skills.is_some() && agent.enabled,
                "Connect this app and its skills folder first."
            );
            self.ensure_separate_copy(agent, id)?;
        }
        if self.state.ledger.links.get(id).cloned().unwrap_or_default() == apps {
            self.state.ledger.link_drafts.remove(id);
        } else {
            self.state.ledger.link_drafts.insert(id.to_owned(), apps);
        }
        Ok(())
    }

    fn available_skill_name(&self, id: &str) -> Result<bool> {
        validate_name(id)?;
        let dir = checked(&self.state.setup.root, &format!("shared/skills/{id}"))?;
        Ok(!self.state.ledger.links.contains_key(id)
            && !self.state.ledger.link_drafts.contains_key(id)
            && (!dir.try_exists()? || empty_folder(&dir))
            && !self
                .state
                .ledger
                .drafts
                .keys()
                .any(|path| skill_id(path).is_some_and(|name| name.eq_ignore_ascii_case(id))))
    }

    pub fn new_skill(
        &mut self,
        title: &str,
        description: &str,
        import: Option<&Path>,
    ) -> Result<String> {
        let bundle = if let Some(folder) = import {
            SkillBundle::from_folder(title, folder)?
        } else {
            let id = skill_name(title)?;
            let description = serde_json::to_string(description.trim())?;
            let text = format!("---\nname: {id}\ndescription: {description}\n---\n\n# {title}\n\n");
            SkillBundle {
                files: BTreeMap::from([(skill_path(&id), text)]),
                id,
                media: BTreeMap::new(),
            }
        };
        self.import_skill(&bundle)?;
        Ok(bundle.id)
    }

    pub fn import_skill(&mut self, bundle: &SkillBundle) -> Result<()> {
        self.require_lock()?;
        let previous = self.state.ledger.clone();
        let result = bundle
            .stage(self)
            .and_then(|_| bundle.store_media(self))
            .and_then(|_| self.save());
        if result.is_err() {
            self.state.ledger = previous;
            let _ = self.clean_draft_media();
        }
        result
    }

    fn rename_original(&self, id: &str) -> Option<&str> {
        self.state
            .ledger
            .renames
            .iter()
            .find(|(new, old)| new.as_str() == id || old.original == id)
            .map(|(_, rename)| rename.original.as_str())
    }

    pub fn change_skill(&mut self, id: &str, rename: Option<&str>) -> Result<()> {
        self.writable()?;
        ensure!(
            self.rename_original(id).is_none(),
            "Apply or undo this rename before making another change to the skill name."
        );
        let files = self.skill_files(id, true)?;
        ensure!(
            files.iter().any(|v| v == &skill_path(id)),
            "Choose a shared skill."
        );
        ensure!(
            rename.is_none() || !self.skill_disabled(id)?,
            "Enable this skill before renaming it."
        );
        let new_id = rename.map(slug);
        if let Some(next) = &new_id {
            ensure!(
                next != id && self.available_skill_name(next)?,
                "Choose an unused skill name."
            );
            let ledger = &mut self.state.ledger;
            let saved = Rename {
                original: id.to_owned(),
                edits: ledger
                    .drafts
                    .iter()
                    .filter(|(path, _)| skill_id(path) == Some(id))
                    .map(|(path, edit)| (path.clone(), edit.clone()))
                    .collect(),
                links: ledger.link_drafts.get(id).cloned(),
            };
            ledger.renames.insert(next.clone(), saved);
            let links = self.link_targets(id);
            if !links.is_empty() {
                self.state.ledger.link_drafts.insert(next.clone(), links);
            }
        }
        for path in files {
            let doc = self.document(&path)?;
            ensure!(!doc.conflict, "Resolve this skill’s external edits first.");
            if let Some(next) = &new_id {
                let destination = path.replacen(
                    &format!("shared/skills/{id}/"),
                    &format!("shared/skills/{next}/"),
                    1,
                );
                let mut text = doc.text;
                if path == skill_path(id) {
                    text = text.replacen(&format!("name: {id}\n"), &format!("name: {next}\n"), 1);
                    if let Some(title) = rename {
                        if let Some(line) = text
                            .lines()
                            .find(|v| v.starts_with("# "))
                            .map(str::to_owned)
                        {
                            text = text.replacen(&line, &format!("# {title}"), 1);
                        }
                    }
                }
                self.revise(&destination, Some(text), None)?;
            }
            self.revise(&path, None, doc.base)?;
        }
        if self.state.ledger.links.contains_key(id) {
            self.state
                .ledger
                .link_drafts
                .insert(id.into(), BTreeSet::new());
        } else {
            self.state.ledger.link_drafts.remove(id);
        }
        self.save()
    }

    pub fn discard_skill(&mut self, id: &str) -> Result<()> {
        validate_name(id)?;
        let ledger = &mut self.state.ledger;
        if let Some(new_id) = ledger
            .renames
            .iter()
            .find(|(new, old)| new.as_str() == id || old.original == id)
            .map(|(new, _)| new.clone())
        {
            let saved = ledger
                .renames
                .remove(&new_id)
                .context("This rename has already been undone.")?;
            ledger.drafts.retain(|path, _| {
                !skill_id(path).is_some_and(|v| v == new_id || v == saved.original)
            });
            ledger.drafts.extend(saved.edits);
            ledger.link_drafts.remove(&new_id);
            ledger.link_drafts.remove(&saved.original);
            if let Some(apps) = saved.links {
                ledger.link_drafts.insert(saved.original, apps);
            }
        } else {
            ledger.drafts.retain(|path, _| skill_id(path) != Some(id));
            ledger.link_drafts.remove(id);
        }
        self.save()
    }

    pub fn proposed_copies(
        &self,
        targets: &BTreeSet<String>,
        only: Option<&str>,
    ) -> Result<BTreeMap<PathBuf, (String, String)>> {
        let mut desired = BTreeMap::new();
        let ledger = &self.state.ledger;
        let names = ledger
            .links
            .keys()
            .chain(ledger.link_drafts.keys())
            .filter(|id| only.is_none_or(|wanted| wanted == id.as_str()))
            .collect::<BTreeSet<_>>();
        for id in names {
            let mut apps = self.link_targets(id);
            apps.retain(|app| targets.contains(app));
            if apps.is_empty() {
                continue;
            }
            let files = self.skill_files(id, true)?;
            let disabled = self.skill_disabled(id)?;
            ensure!(
                files.contains(&skill_path(id)),
                "A linked skill needs SKILL.md. Remove its links first."
            );
            for app in apps {
                let agent = self.agent(&app)?;
                self.ensure_separate_copy(agent, id)?;
                let dir = agent
                    .skills
                    .as_ref()
                    .context("The skills folder is no longer connected.")?
                    .join(id);
                check_path(&dir)?;
                ensure!(
                    agent.create_dirs || dir.parent().is_some_and(|p| p.is_dir()),
                    "Choose whether SOPs may create the {} skills folder.",
                    agent.name
                );
                let known = ledger.copies.keys().any(|path| path.starts_with(&dir));
                ensure!(!dir.exists() || known || empty_folder(&dir),
                    "{} already has a local copy of {id}. Keep it and unlink this skill, or choose another name.", agent.name);
                for file in &files {
                    ensure!(valid_source(file), "Choose a supported skill file.");
                    let relative = file
                        .strip_prefix(&format!("shared/skills/{id}/"))
                        .context("Invalid skill path.")?;
                    let path = if relative == ENABLED && disabled {
                        checked(&dir, DISABLED)?
                    } else {
                        checked(&dir, relative)?
                    };
                    let content = self
                        .content(file)?
                        .context("A skill file disappeared. Check the skill again.")?;
                    ensure!(
                        desired.insert(path, (app.clone(), content)).is_none(),
                        "Two skills use the same destination."
                    );
                }
            }
        }
        Ok(desired)
    }
}
