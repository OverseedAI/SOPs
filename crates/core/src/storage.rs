use crate::media;
use anyhow::{bail, ensure, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

pub const FILE_LIMIT: u64 = 2 * 1024 * 1024;
pub const STORE_LIMIT: u64 = 64 * 1024 * 1024;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

pub fn fingerprint<T: Serialize>(value: &T) -> Result<String> {
    Ok(hash(serde_json::to_vec(value)?))
}

pub fn location_key(path: &Path) -> String {
    let name = path.to_string_lossy();
    if !cfg!(any(target_os = "macos", windows)) {
        return name.into_owned();
    }
    let name = name.to_lowercase();
    if cfg!(target_os = "macos")
        && ["/var", "/tmp", "/etc"]
            .iter()
            .any(|prefix| Path::new(&name).starts_with(prefix))
    {
        return format!("/private{name}");
    }
    name
}

pub fn same_location(a: &Path, b: &Path) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        location_key(a) == location_key(b)
    } else {
        a == b
    }
}

pub fn within(path: &Path, directory: &Path) -> bool {
    path.ancestors().any(|part| same_location(part, directory))
}

pub fn safe_name(name: &str) -> bool {
    portable_name(name, false)
}

fn portable_name(name: &str, media_file: bool) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with(['.', '-'])
        && !name.ends_with(['.', ' '])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b) || (media_file && b == b'@'))
        && !matches!(
            stem.as_str(),
            "AUX" | "CON" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

pub fn validate_name(name: &str) -> Result<()> {
    ensure!(
        safe_name(name),
        "Choose a short file name with letters, numbers, dashes or underscores."
    );
    Ok(())
}

pub fn validate_relative(path: &str) -> Result<()> {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or_default();
    ensure!(
        path.len() <= 380
            && portable_name(file, media::is_media(Path::new(file)))
            && parts.all(safe_name),
        "This path is outside the supported setup layout."
    );
    Ok(())
}

pub fn check_path(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|part| matches!(part, Component::ParentDir)),
        "Choose an absolute path without parent references."
    );
    for part in path.ancestors() {
        match fs::symlink_metadata(part) {
            Ok(meta) => {
                #[cfg(target_os = "macos")]
                if part == Path::new("/var")
                    || part == Path::new("/tmp")
                    || part == Path::new("/etc")
                {
                    continue;
                }
                ensure!(
                    !meta.file_type().is_symlink(),
                    "This path uses a symbolic link. Choose the original folder or file."
                );
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(
                        meta.file_attributes() & 0x400 == 0,
                        "Choose a folder without a Windows junction or link."
                    );
                }
                if part != path {
                    ensure!(
                        meta.is_dir(),
                        "A file is in the way of the selected folder."
                    );
                }
                #[cfg(unix)]
                if meta.is_file() {
                    use std::os::unix::fs::MetadataExt;
                    ensure!(
                        meta.nlink() == 1,
                        "A file has more than one link. Choose a regular file."
                    );
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => bail!("SOPs cannot inspect this location. Check the folder permissions."),
        }
    }
    Ok(())
}

pub fn checked(root: &Path, relative: &str) -> Result<PathBuf> {
    validate_relative(relative)?;
    let path = root.join(relative);
    check_path(&path)?;
    Ok(path)
}

pub fn read_text(path: &Path, limit: u64) -> Result<Option<String>> {
    check_path(path)?;
    match fs::metadata(path) {
        Ok(meta) => {
            ensure!(meta.is_file(), "Choose a regular text file.");
            ensure!(
                meta.len() <= limit,
                "This file is too large to open safely."
            );
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => bail!("Cannot open this file. Check your access to the folder."),
    }
    let mut text = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)
        .context("Only UTF-8 text files can be opened.")?;
    ensure!(
        text.len() as u64 <= limit && !text.contains('\0'),
        "Choose a smaller UTF-8 text file."
    );
    Ok(Some(text))
}

pub fn read(path: &Path) -> Result<Option<String>> {
    if media::is_media(path) {
        return Ok(media::bytes(path)?.map(|data| media::summary(&data)));
    }
    read_text(path, FILE_LIMIT)
}

pub fn json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    read_text(path, STORE_LIMIT)?
        .map(|text| {
            serde_json::from_str(&text)
                .context("SOPs could not read a saved record. Your files have been left intact.")
        })
        .transpose()
}

pub fn private_dir(path: &Path) -> Result<()> {
    check_path(path)?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(path)
        .context("SOPs cannot create this folder. Check its permissions.")?;
    check_path(path)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(
        bytes.len() as u64 <= STORE_LIMIT,
        "This set of changes is too large. Review fewer files at once."
    );
    atomic(path, &bytes, false)
}

pub fn atomic(path: &Path, bytes: &[u8], create_only: bool) -> Result<()> {
    check_path(path)?;
    let parent = path.parent().context("Choose a file in a folder.")?;
    private_dir(parent)?;
    let mut tmp = NamedTempFile::new_in(parent).context("SOPs cannot write to this folder.")?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    check_path(path)?;
    if create_only {
        tmp.persist_noclobber(path)
            .map_err(|e| e.error)
            .context("A new file appeared. Review it first.")?;
    } else {
        if let Ok(meta) = fs::metadata(path) {
            ensure!(
                meta.is_file() && !meta.permissions().readonly(),
                "The selected file is read-only."
            );
            tmp.as_file().set_permissions(meta.permissions())?;
        }
        tmp.persist(path)
            .map_err(|e| e.error)
            .context("SOPs cannot replace the selected file.")?;
    }
    Ok(())
}

pub fn replace(
    media_root: &Path,
    path: &Path,
    before: &Option<String>,
    after: &Option<String>,
) -> Result<()> {
    ensure!(
        read(path)? == *before,
        "A file changed after review. Review the new version first."
    );
    if before == after {
        return Ok(());
    }
    if let Some(content) = after {
        ensure!(
            content.len() as u64 <= FILE_LIMIT,
            "The combined file would exceed 2 MB."
        );
        if media::is_media(path) {
            atomic(path, &media::load(media_root, content)?, before.is_none())?;
        } else {
            atomic(path, content.as_bytes(), before.is_none())?;
        }
    } else if before.is_some() {
        fs::remove_file(path)?;
    }
    ensure!(
        read(path)? == *after,
        "The new file could not be verified. Open History to recover the original."
    );
    Ok(())
}

pub fn lock(dir: &Path) -> Result<File> {
    private_dir(dir)?;
    let path = dir.join("workspace.lock");
    check_path(&path)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()
        .context("SOPs cannot lock this setup. Close any other editor and try again.")?;
    Ok(file)
}
