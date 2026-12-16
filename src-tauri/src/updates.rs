use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{async_runtime::Mutex, ipc::Channel, AppHandle, Manager, State, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

const FEEDS: &str = "https://raw.githubusercontent.com/OverseedAI/SOPs/updates";
const RELEASES: &str = "https://github.com/OverseedAI/SOPs/releases/download";
const BUSY: &str = "Another app update is in progress.";
const UNVERIFIED: &str = "SOPs couldn’t verify this update. Your installed app is unchanged. Check again for a fresh copy.";
const STORAGE: &str =
    "SOPs couldn’t save the update. Check the available disk space and try again.";

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    Stable,
    Preview,
}

impl Track {
    fn feed(self) -> String {
        let channel = match self {
            Self::Stable => "stable",
            Self::Preview => "preview",
        };
        format!("{FEEDS}/{channel}.json")
    }

    fn accepts(self, current: &Version, next: &Version) -> bool {
        next.cmp_precedence(current).is_gt()
            && next.build.is_empty()
            && (next.pre.is_empty() || self == Self::Preview)
    }
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Installation {
    Automatic,
    Development,
    #[cfg(target_os = "linux")]
    PackageManager,
    #[cfg(target_os = "macos")]
    Applications,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVersion {
    version: String,
    installation: Installation,
    #[cfg(target_os = "macos")]
    location: Option<crate::applications::Offer>,
}

#[derive(Serialize)]
pub struct Release {
    version: String,
    notes: String,
}

struct Prepared {
    update: Update,
    track: Track,
    path: PathBuf,
}

pub struct Updates {
    installation: Installation,
    prepared: Mutex<Option<Prepared>>,
}

impl Updates {
    pub fn new(disposable: bool) -> Self {
        let installation = if disposable || cfg!(debug_assertions) {
            Installation::Development
        } else {
            installation()
        };
        Self {
            installation,
            prepared: Mutex::new(None),
        }
    }

    pub fn installation(&self) -> Installation {
        self.installation
    }
}

fn installation() -> Installation {
    #[cfg(target_os = "linux")]
    if tauri::utils::platform::bundle_type() != Some(tauri::utils::config::BundleType::AppImage)
        || std::env::var_os("APPIMAGE").is_none()
    {
        return Installation::PackageManager;
    }
    #[cfg(target_os = "macos")]
    {
        let Some(path) = crate::applications::bundle() else {
            return Installation::Development;
        };
        if crate::applications::needs_install(&path) {
            return Installation::Applications;
        }
    }
    Installation::Automatic
}

#[tauri::command]
pub async fn app_version(
    app: AppHandle,
    updates: State<'_, Updates>,
) -> Result<AppVersion, String> {
    let installation = updates.installation();
    #[cfg(target_os = "macos")]
    let location = if installation == Installation::Applications {
        Some(crate::applications::offer(&app))
    } else {
        None
    };
    Ok(AppVersion {
        version: app.package_info().version.to_string(),
        installation,
        #[cfg(target_os = "macos")]
        location,
    })
}

fn expected_url(version: &str) -> String {
    #[cfg(target_os = "macos")]
    let package = "SOPs-universal.app.tar.gz";
    #[cfg(target_os = "windows")]
    let package = "SOPs-x86_64-setup.exe";
    #[cfg(target_os = "linux")]
    let package = format!("SOPs-{}.AppImage", std::env::consts::ARCH);
    format!("{RELEASES}/v{version}/{package}")
}

fn update_error(err: Error) -> String {
    match err {
        Error::ReleaseNotFound => {
            "No release information is available for this channel yet. Check again later."
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => {
            "This release isn’t available for this computer yet. Check again later."
        }
        Error::Reqwest(_) | Error::Network(_) => {
            "SOPs couldn’t reach GitHub. Check your connection and try again."
        }
        _ => UNVERIFIED,
    }
    .into()
}

fn cached(path: &Path) -> Option<Vec<u8>> {
    const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PACKAGE {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(MAX_PACKAGE)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn store(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.persist(path)?;
    Ok(())
}

#[tauri::command]
pub async fn prepare_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    track: Track,
    progress: Channel<Option<u8>>,
) -> Result<Option<Release>, String> {
    if updates.installation() != Installation::Automatic {
        return Err("This copy of SOPs can’t update itself.".into());
    }
    let mut slot = updates.prepared.try_lock().map_err(|_| BUSY)?;
    let url = Url::parse(&track.feed()).map_err(|_| UNVERIFIED)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(update_error)?
        .version_comparator(move |current, release| track.accepts(&current, &release.version))
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(update_error)?;
    let path = app
        .path()
        .app_cache_dir()
        .map_err(|_| STORAGE)?
        .join("app-update");
    let Some(mut update) = updater.check().await.map_err(update_error)? else {
        *slot = None;
        let _ = fs::remove_file(path);
        return Ok(None);
    };
    if update.download_url.as_str() != expected_url(&update.version) {
        return Err(UNVERIFIED.into());
    }
    update.timeout = Some(Duration::from_secs(900));
    if !cached(&path).is_some_and(|bytes| update.verify(&bytes).is_ok()) {
        let _ = progress.send(None);
        let mut received = 0;
        let mut last = 0;
        let bytes = update
            .download(
                |chunk, total| {
                    received += chunk as u64;
                    if let Some(total) = total.filter(|size| *size > 0) {
                        let percent = (received.saturating_mul(100) / total).min(99) as u8;
                        if percent > last {
                            last = percent;
                            let _ = progress.send(Some(percent));
                        }
                    }
                },
                || {},
            )
            .await
            .map_err(update_error)?;
        store(&path, &bytes).map_err(|_| STORAGE)?;
    }
    let release = Release {
        version: update.version.clone(),
        notes: update
            .body
            .as_deref()
            .unwrap_or_default()
            .chars()
            .take(4000)
            .collect(),
    };
    *slot = Some(Prepared {
        update,
        track,
        path,
    });
    Ok(Some(release))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    track: Track,
    version: String,
) -> Result<(), String> {
    let slot = updates.prepared.try_lock().map_err(|_| BUSY)?;
    let ready = slot
        .as_ref()
        .filter(|p| p.track == track && p.update.version == version)
        .ok_or("Check for app updates again before restarting.")?;
    let bytes =
        cached(&ready.path).ok_or("The download is missing. Check for app updates again.")?;
    ready.update.install(bytes).map_err(|err| match err {
        Error::Io(_) => "SOPs couldn’t replace the app. Check the install folder’s permissions and free space, then try again.".to_string(),
        _ => update_error(err),
    })?;
    app.request_restart();
    Ok(())
}
