use crate::{
    profile::Workspace,
    review::{Kind, Review},
    storage::*,
};
use anyhow::{ensure, Context, Result};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MEDIA_LIMIT: u64 = 16 * 1024 * 1024;

pub fn is_media(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png"
                    | "gif"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "avif"
                    | "ico"
                    | "mp4"
                    | "mov"
                    | "webm"
                    | "mp3"
                    | "wav"
                    | "ogg"
                    | "m4a"
                    | "woff"
                    | "woff2"
                    | "ttf"
                    | "otf"
                    | "pdf"
            )
        })
}

pub fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    check_path(path)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let meta = fs::metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= MEDIA_LIMIT,
        "Choose a regular asset file up to 16 MB."
    );
    let mut data = Vec::new();
    File::open(path)?
        .take(MEDIA_LIMIT + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 <= MEDIA_LIMIT,
        "Choose an asset up to 16 MB."
    );
    Ok(Some(data))
}

pub fn summary(data: &[u8]) -> String {
    format!(
        "Bundled asset · {} bytes · SHA-256 {}",
        data.len(),
        hash(data)
    )
}

fn digest(reference: &str) -> Result<&str> {
    reference
        .split_whitespace()
        .next_back()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("This asset is missing its checksum. Import the skill again.")
}

fn location(root: &Path, reference: &str) -> Result<PathBuf> {
    checked(root, digest(reference)?)
}

pub fn load(root: &Path, reference: &str) -> Result<Vec<u8>> {
    let data = bytes(&location(root, reference)?)?
        .context("A bundled asset is missing. Import the skill again.")?;
    ensure!(
        summary(&data) == reference,
        "A bundled asset changed. Review the skill again."
    );
    Ok(data)
}

pub fn store(root: &Path, reference: &str, data: &[u8]) -> Result<()> {
    let path = location(root, reference)?;
    ensure!(
        summary(data) == reference,
        "A bundled asset changed. Review the skill again."
    );
    if !path.try_exists()? {
        atomic(&path, data, true)?;
    } else {
        load(root, reference)?;
    }
    Ok(())
}

impl Workspace {
    pub(crate) fn draft_media(&self) -> PathBuf {
        self.profile.data.join("draft-media")
    }

    pub(crate) fn saved_media(&self) -> PathBuf {
        self.profile.data.join("media")
    }

    pub(crate) fn clean_draft_media(&self) -> Result<()> {
        let folder = self.draft_media();
        check_path(&folder)?;
        if !folder.is_dir() {
            return Ok(());
        }
        let ledger = &self.state.ledger;
        let keep = ledger
            .drafts
            .iter()
            .chain(
                ledger
                    .renames
                    .values()
                    .flat_map(|rename| rename.edits.iter()),
            )
            .filter(|(id, _)| is_media(Path::new(id)))
            .filter_map(|(_, draft)| draft.text.as_deref())
            .map(digest)
            .collect::<Result<BTreeSet<_>>>()?;
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(key) = name.to_str() else { continue };
            if key.len() == 64
                && key.bytes().all(|b| b.is_ascii_hexdigit())
                && !keep.contains(key)
                && entry.file_type()?.is_file()
            {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    pub(crate) fn back_up_media(&self, plan: &Review) -> Result<()> {
        let root = self.saved_media();
        let mut saved = BTreeSet::new();
        for change in &plan.changes {
            if !is_media(&change.path) {
                continue;
            }
            if let Some(reference) = &change.before {
                let data = bytes(&change.path)?.context("An asset disappeared after review.")?;
                store(&root, reference, &data)?;
                saved.insert(reference);
            }
        }
        for change in &plan.changes {
            if !is_media(&change.path) {
                continue;
            }
            let Some(reference) = &change.after else {
                continue;
            };
            if !saved.insert(reference) {
                continue;
            }
            if location(&root, reference)?.try_exists()? {
                load(&root, reference)?;
                continue;
            }
            let mut data = bytes(&location(&self.draft_media(), reference)?)?;
            if data.is_none() && change.kind == Kind::Skill {
                let skills = self
                    .agent(&change.id)?
                    .skills
                    .as_ref()
                    .context("Choose a connected skills folder.")?;
                let source = self
                    .state
                    .setup
                    .root
                    .join("shared/skills")
                    .join(change.path.strip_prefix(skills)?);
                data = bytes(&source)?;
            }
            store(
                &root,
                reference,
                &data.context("A bundled asset is missing. Import the skill again.")?,
            )?;
        }
        Ok(())
    }
}
