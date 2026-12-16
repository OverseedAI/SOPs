use crate::updates::{Installation, Updates};
use rustix::fs::{access, renameat_with, Access, RenameFlags, CWD};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tauri::{AppHandle, Manager, State};

const INSTALL_ERROR: &str = "Couldn’t install SOPs. Quit SOPs and drag the app from the disk image into Applications in Finder.";
const BLOCKED: &str = "A different app or an unverified copy already uses this name. Check it in Applications before installing SOPs.";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Offer {
    Copy,
    Replace,
    Open,
    Inspect,
}

pub fn bundle() -> Option<PathBuf> {
    let exe = tauri::utils::platform::current_exe().ok()?;
    let path = exe.parent()?.parent()?.parent()?;
    path.extension()
        .is_some_and(|ext| ext == "app")
        .then(|| path.to_owned())
}

pub fn needs_install(path: &Path) -> bool {
    path.starts_with("/Volumes")
        || path.components().any(|part| {
            matches!(
                part.as_os_str().to_str(),
                Some("Downloads" | "AppTranslocation")
            )
        })
}

fn destination(app: &AppHandle) -> Option<PathBuf> {
    let global = Path::new("/Applications");
    let local = app.path().home_dir().ok()?.join("Applications/SOPs.app");
    let system = global.join("SOPs.app");
    if system.exists() || (!local.exists() && access(global, Access::WRITE_OK).is_ok()) {
        Some(system)
    } else {
        Some(local)
    }
}

fn verified(path: &Path) -> bool {
    !path.is_symlink()
        && Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(path)
            .output()
            .is_ok_and(|result| result.status.success())
}

fn identity(path: &Path) -> Option<(String, String)> {
    let details = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8(details.stderr).ok()?;
    let field = |name| {
        text.lines()
            .find_map(|s| s.strip_prefix(name))
            .map(str::to_owned)
    };
    Some((field("TeamIdentifier=")?, field("CDHash=")?))
}

fn existing_version(path: &Path, identifier: &str) -> Option<Version> {
    let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let info = info.as_dictionary()?;
    if info.get("CFBundleIdentifier")?.as_string()? != identifier || !verified(path) {
        return None;
    }
    Version::parse(info.get("CFBundleShortVersionString")?.as_string()?).ok()
}

fn assess(source: &Path, target: &Path, id: &str, current: &Version) -> Offer {
    if !target.exists() && !target.is_symlink() {
        return Offer::Copy;
    }
    let Some(version) = existing_version(target, id) else {
        return Offer::Inspect;
    };
    let (Some((ours, hash)), Some((theirs, other))) = (identity(source), identity(target)) else {
        return Offer::Inspect;
    };
    let same_team = ours == theirs
        && ours.len() == 10
        && ours.bytes().all(|b| b.is_ascii_alphanumeric())
        && Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "-R"])
            .arg(format!(
                r#"anchor apple generic and certificate leaf[subject.OU] = "{ours}""#
            ))
            .arg(target)
            .output()
            .is_ok_and(|result| result.status.success());
    if version < *current && (same_team || theirs == "not set") {
        Offer::Replace
    } else if version >= *current && (same_team || hash == other) {
        Offer::Open
    } else {
        Offer::Inspect
    }
}

pub fn offer(app: &AppHandle) -> Offer {
    match (bundle(), destination(app)) {
        (Some(source), Some(target)) => assess(
            &source,
            &target,
            &app.config().identifier,
            &app.package_info().version,
        ),
        _ => Offer::Inspect,
    }
}

fn copy_verified(
    source: &Path,
    target: &Path,
    replace: bool,
) -> Result<tempfile::TempDir, &'static str> {
    let dir = target.parent().ok_or(INSTALL_ERROR)?;
    fs::create_dir_all(dir).map_err(|_| INSTALL_ERROR)?;
    let staging = tempfile::Builder::new()
        .prefix(".SOPs-")
        .tempdir_in(dir)
        .map_err(|_| INSTALL_ERROR)?;
    let copy = staging.path().join("SOPs.app");
    let previous = if replace {
        Some(identity(target).ok_or(BLOCKED)?)
    } else {
        None
    };
    let original = identity(source).ok_or(INSTALL_ERROR)?;
    let result = Command::new("/usr/bin/ditto")
        .arg(source)
        .arg(&copy)
        .output()
        .map_err(|_| INSTALL_ERROR)?;
    if !result.status.success()
        || !verified(&copy)
        || identity(&copy) != Some(original)
        || (replace && (target.is_symlink() || identity(target) != previous))
    {
        return Err(INSTALL_ERROR);
    }
    let flags = if replace {
        RenameFlags::EXCHANGE
    } else {
        RenameFlags::NOREPLACE
    };
    renameat_with(CWD, &copy, CWD, target, flags).map_err(|_| INSTALL_ERROR)?;
    Ok(staging)
}

#[tauri::command]
pub async fn install_in_applications(
    app: AppHandle,
    updates: State<'_, Updates>,
    action: Offer,
) -> Result<(), String> {
    if updates.installation() != Installation::Applications || offer(&app) != action {
        return Err("The installed app has changed. Reopen SOPs and try again.".into());
    }
    let source = bundle().ok_or(INSTALL_ERROR)?;
    let target = destination(&app).ok_or(INSTALL_ERROR)?;
    if action == Offer::Inspect {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(target).status();
        return Err(BLOCKED.into());
    }
    let staged = if action == Offer::Open {
        None
    } else {
        Some(copy_verified(&source, &target, action == Offer::Replace)?)
    };
    tauri_plugin_single_instance::destroy(&app);
    if !Command::new("/usr/bin/open")
        .arg("-n")
        .arg(&target)
        .status()
        .is_ok_and(|s| s.success())
    {
        if let Some(staging) = staged.filter(|_| action == Offer::Replace) {
            let backup = staging.path().join("SOPs.app");
            if renameat_with(CWD, backup, CWD, target, RenameFlags::EXCHANGE).is_err() {
                let saved = staging.keep().join("SOPs.app");
                return Err(format!(
                    "Couldn’t open SOPs. Your previous copy is at {}.",
                    saved.display()
                ));
            }
        }
        return Err(INSTALL_ERROR.into());
    }
    drop(staged);
    app.exit(0);
    Ok(())
}
