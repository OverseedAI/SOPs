use anyhow::{anyhow, bail, ensure, Context, Result};
use flate2::read::MultiGzDecoder;
use reqwest::{blocking::Client, redirect, StatusCode, Url};
use std::{
    collections::{hash_map, BTreeSet, HashMap},
    fs::{self, File},
    io::{self, BufReader, Read, Seek, Write},
    str,
    time::{Duration, Instant},
};
use tar::{Archive, Entry, EntryType};
use tempfile::TempDir;

const COMPRESSED_LIMIT: u64 = 32 * 1024 * 1024;
const TAR_LIMIT: u64 = 128 * 1024 * 1024;
const ENTRY_LIMIT: usize = 25_000;
const PATH_LIMIT: usize = 4096;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30);
const SKILL_FILE: &str = "SKILL.md";
const BAD_URL: &str = "Enter an HTTPS GitHub repository, folder, or SKILL.md link.";
const OFFLINE: &str = "The download from GitHub failed. Check your connection and try again.";
const UNSAFE_PATH: &str = "The GitHub archive contains an unsafe path.";
const INVALID_ARCHIVE: &str = "GitHub returned an unreadable repository archive.";
const COLLISION: &str = "The skill contains paths that conflict on disk.";

pub enum GithubSkill {
    Choose(Vec<String>),
    Ready {
        path: String,
        bundle: crate::skills::SkillBundle,
    },
}

struct Source {
    archive: Url,
    repo: String,
    selection: Selection,
}

enum Selection {
    All,
    Tree(String),
    Exact(String),
}

pub fn download(url: &str, skill: Option<&str>, name: Option<&str>) -> Result<GithubSkill> {
    let source = parse_source(url, skill)?;
    let compressed = fetch(source.archive)?;
    import_archive(compressed, &source.repo, &source.selection, name)
}

fn parse_source(url: &str, skill: Option<&str>) -> Result<Source> {
    let url = url.trim();
    ensure!(
        url.len() <= PATH_LIMIT && !url.contains('\\') && !url.chars().any(char::is_control),
        "{BAD_URL}"
    );
    let (scheme, rest) = url.split_once("://").context(BAD_URL)?;
    let (host, path) = rest.split_once('/').context(BAD_URL)?;
    ensure!(
        scheme.eq_ignore_ascii_case("https") && host.eq_ignore_ascii_case("github.com"),
        "{BAD_URL}"
    );
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts = path
        .split('/')
        .map(decode_segment)
        .collect::<Result<Vec<_>>>()?;
    let [owner, repo, extra @ ..] = parts.as_slice() else {
        bail!("{BAD_URL}");
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    ensure!(
        !owner.is_empty()
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !matches!(repo, "" | "." | "..")
            && repo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "{BAD_URL}"
    );
    let (reference, selection) = match extra {
        [] => ("HEAD", Selection::All),
        [kind, reference, path @ ..] => {
            ensure!(
                reference
                    .split('/')
                    .all(|part| !matches!(part, "" | "." | ".."))
                    && !reference.contains('\\')
                    && !reference.chars().any(char::is_control),
                "{BAD_URL}"
            );
            let selection = match kind.as_str() {
                "tree" if path.is_empty() => Selection::All,
                "tree" => Selection::Tree(url_folder(path)?),
                "blob" => {
                    let Some((file, folder)) = path.split_last() else {
                        bail!("{BAD_URL}");
                    };
                    ensure!(file == SKILL_FILE, "Choose a link to SKILL.md.");
                    Selection::Exact(url_folder(folder)?)
                }
                _ => bail!("{BAD_URL}"),
            };
            (reference.as_str(), selection)
        }
        _ => bail!("{BAD_URL}"),
    };
    let selection = match skill {
        Some(folder) => {
            let folder = folder.strip_suffix('/').unwrap_or(folder);
            ensure!(
                folder == "." || (!folder.is_empty() && safe_path(folder)),
                "Choose a repository-relative skill folder or enter '.' for the repository root."
            );
            Selection::Exact(if folder == "." {
                String::new()
            } else {
                folder.to_owned()
            })
        }
        None => selection,
    };
    let mut archive = Url::parse("https://codeload.github.com")?;
    archive
        .path_segments_mut()
        .map_err(|_| anyhow!("{BAD_URL}"))?
        .extend([owner.as_str(), repo, "tar.gz"])
        .extend(reference.split('/'));
    Ok(Source {
        archive,
        repo: repo.to_owned(),
        selection,
    })
}

fn decode_segment(segment: &str) -> Result<String> {
    Ok(percent_encoding::percent_decode_str(segment)
        .decode_utf8()
        .context(BAD_URL)?
        .into_owned())
}

fn url_folder(parts: &[String]) -> Result<String> {
    ensure!(parts.iter().all(|part| safe_component(part)), "{BAD_URL}");
    Ok(parts.join("/"))
}

fn safe_path(path: &str) -> bool {
    path.len() <= PATH_LIMIT && path.split('/').all(safe_component)
}

fn safe_component(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !part.is_empty()
        && part.len() <= 255
        && !part.ends_with(['.', ' '])
        && !part.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !part.chars().any(char::is_control)
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

fn fetch(url: Url) -> Result<File> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .referer(false)
        .connect_timeout(Duration::from_secs(7))
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|_| anyhow!(OFFLINE))?;
    let started = Instant::now();
    let mut response = client.get(url).send().map_err(|_| anyhow!(OFFLINE))?;
    match response.status() {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND => bail!(
            "GitHub could not find that public repository or revision. Check the link or use a commit permalink."
        ),
        StatusCode::TOO_MANY_REQUESTS => bail!("GitHub is limiting downloads. Try again in a minute."),
        _ => bail!("{OFFLINE}"),
    }
    let too_large = "That GitHub archive is too large. Import a local skill folder instead.";
    ensure!(
        response.content_length().unwrap_or(0) <= COMPRESSED_LIMIT,
        "{too_large}"
    );
    let mut compressed = tempfile::tempfile().context("Could not stage the GitHub download.")?;
    let mut limited = response.by_ref().take(COMPRESSED_LIMIT + 1);
    let mut buffer = [0; 32 * 1024];
    loop {
        let size = limited.read(&mut buffer).map_err(|_| anyhow!(OFFLINE))?;
        ensure!(started.elapsed() < DOWNLOAD_TIMEOUT, "{OFFLINE}");
        if size == 0 {
            break;
        }
        compressed
            .write_all(&buffer[..size])
            .context("Could not stage the GitHub download.")?;
    }
    ensure!(limited.limit() != 0, "{too_large}");
    compressed.rewind()?;
    Ok(compressed)
}

fn import_archive(
    compressed: impl Read,
    repo: &str,
    selection: &Selection,
    name: Option<&str>,
) -> Result<GithubSkill> {
    let mut archive = tempfile::tempfile().context("Could not stage the GitHub archive.")?;
    let mut expanded = MultiGzDecoder::new(BufReader::new(compressed)).take(TAR_LIMIT + 1);
    let size = io::copy(&mut expanded, &mut archive).context(INVALID_ARCHIVE)?;
    ensure!(
        size <= TAR_LIMIT,
        "That GitHub archive expands beyond the import limit. Import a local skill folder instead."
    );
    archive.rewind()?;
    let mut candidates = find_skills(BufReader::new(&mut archive), selection)?;
    if candidates.len() > 1 {
        let paths = candidates
            .into_iter()
            .map(|path| if path.is_empty() { ".".into() } else { path })
            .collect();
        return Ok(GithubSkill::Choose(paths));
    }
    let selected = candidates
        .pop_first()
        .context("No skill with a regular SKILL.md was found at that GitHub location.")?;
    archive.rewind()?;
    let folder = tempfile::tempdir().context("Could not create a temporary skill folder.")?;
    extract_skill(BufReader::new(archive), &selected, &folder)?;
    let default_name = selected
        .rsplit('/')
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(repo);
    let bundle =
        crate::skills::SkillBundle::from_folder(name.unwrap_or(default_name), folder.path())?;
    Ok(GithubSkill::Ready {
        path: if selected.is_empty() {
            ".".into()
        } else {
            selected
        },
        bundle,
    })
}

fn visit_archive<R: Read>(
    reader: R,
    mut visit: impl FnMut(&[u8], &mut Entry<'_, R>) -> Result<()>,
) -> Result<()> {
    let mut archive = Archive::new(reader);
    let mut archive_root = None;
    for (index, entry) in archive.entries().context(INVALID_ARCHIVE)?.enumerate() {
        ensure!(
            index < ENTRY_LIMIT,
            "That GitHub archive contains too many items. Import a local skill folder instead."
        );
        let mut entry = entry.context(INVALID_ARCHIVE)?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            continue;
        }
        let path = entry.path_bytes().into_owned();
        let path = if kind.is_dir() {
            path.strip_suffix(b"/").unwrap_or(&path)
        } else {
            &path
        };
        let mut parts = path.splitn(2, |&byte| byte == b'/');
        let root = parts.next().unwrap_or_default();
        let relative = parts.next().unwrap_or_default();
        if archive_root.is_none() {
            ensure!(
                str::from_utf8(root).is_ok_and(safe_component),
                "{UNSAFE_PATH}"
            );
            archive_root = Some(root.to_vec());
        }
        ensure!(
            archive_root.as_deref() == Some(root) && (!relative.is_empty() || kind.is_dir()),
            "{UNSAFE_PATH}"
        );
        visit(relative, &mut entry)?;
    }
    Ok(())
}

fn find_skills(reader: impl Read, selection: &Selection) -> Result<BTreeSet<String>> {
    let mut candidates = BTreeSet::new();
    visit_archive(reader, |path, entry| {
        let Ok(path) = str::from_utf8(path) else {
            return Ok(());
        };
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        if file != SKILL_FILE
            || !entry.header().entry_type().is_file()
            || !(folder.is_empty() || safe_path(folder))
        {
            return Ok(());
        }
        let in_scope = match selection {
            Selection::All => true,
            Selection::Exact(selected) => folder == selected,
            Selection::Tree(selected) => {
                folder == selected
                    || folder
                        .strip_prefix(selected)
                        .is_some_and(|rest| rest.starts_with('/'))
            }
        };
        if in_scope {
            candidates.insert(folder.to_owned());
        }
        Ok(())
    })?;
    if let Selection::Tree(folder) = selection {
        if let Some(exact) = candidates.take(folder) {
            return Ok(BTreeSet::from([exact]));
        }
    }
    Ok(candidates)
}

fn extract_skill(reader: impl Read, selected: &str, folder: &TempDir) -> Result<()> {
    let mut paths = HashMap::new();
    visit_archive(reader, |path, entry| {
        let path = String::from_utf8_lossy(path);
        let Some(relative) = selected_relative(&path, selected)? else {
            return Ok(());
        };
        let kind = entry.header().entry_type();
        ensure!(
            matches!(path, std::borrow::Cow::Borrowed(_)) && (path.is_empty() || safe_path(&path)),
            "{UNSAFE_PATH}"
        );
        if relative.is_empty() {
            ensure!(
                kind.is_dir(),
                "A link or file is in the way of the selected skill folder."
            );
            return Ok(());
        }
        ensure!(
            kind.is_file() || kind.is_dir(),
            "The skill contains a link or special file."
        );
        if selected.is_empty()
            && matches!(
                relative.split('/').next(),
                Some(".github" | ".gitignore" | ".gitattributes")
            )
        {
            return Ok(());
        }
        stage_entry(folder, relative, kind, entry, &mut paths)
    })
}

fn selected_relative<'a>(path: &'a str, selected: &str) -> Result<Option<&'a str>> {
    if selected.is_empty() || path.is_empty() {
        return Ok(Some(path));
    }
    let mut rest = path;
    let mut exact_case = true;
    for expected in selected.split('/') {
        let (part, remaining) = rest.split_once(['/', '\\']).unwrap_or((rest, ""));
        if part.to_uppercase() != expected.to_uppercase() {
            return Ok(None);
        }
        exact_case &= part == expected;
        rest = remaining;
        if rest.is_empty() {
            break;
        }
    }
    ensure!(exact_case, "{COLLISION}");
    ensure!(!path.contains('\\'), "{UNSAFE_PATH}");
    Ok(Some(rest))
}

struct StagedPath {
    id: usize,
    name: String,
    directory: bool,
}

fn stage_entry<R: Read>(
    folder: &TempDir,
    relative: &str,
    kind: EntryType,
    entry: &mut Entry<'_, R>,
    paths: &mut HashMap<(usize, String), StagedPath>,
) -> Result<()> {
    let mut destination = folder.path().to_path_buf();
    let mut parent = 0;
    let mut components = relative.split('/').peekable();
    while let Some(part) = components.next() {
        destination.push(part);
        let directory = components.peek().is_some() || kind.is_dir();
        let id = paths.len() + 1;
        match paths.entry((parent, part.to_uppercase())) {
            hash_map::Entry::Occupied(existing) => {
                let existing = existing.get();
                ensure!(
                    existing.name == part && existing.directory && directory,
                    "{COLLISION}"
                );
                parent = existing.id;
            }
            hash_map::Entry::Vacant(slot) => {
                ensure!(
                    id <= crate::skills::SKILL_ENTRY_LIMIT,
                    "That GitHub skill contains too many files and folders."
                );
                if directory {
                    fs::create_dir(&destination).context(COLLISION)?;
                } else {
                    let mut file = File::create_new(&destination).context(COLLISION)?;
                    let size =
                        io::copy(entry, &mut file).context("Could not stage a skill file.")?;
                    ensure!(size == entry.size(), "{INVALID_ARCHIVE}");
                }
                slot.insert(StagedPath {
                    id,
                    name: part.to_owned(),
                    directory,
                });
                parent = id;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use tar::{Builder, Header};

    fn fixture(entries: &[(&[u8], EntryType, &[u8])]) -> Vec<u8> {
        let mut archive = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for &(path, kind, content) in entries {
            let mut header = Header::new_ustar();
            header.as_ustar_mut().unwrap().name[..path.len()].copy_from_slice(path);
            header.set_entry_type(kind);
            header.set_mode(0o755);
            header.set_size(content.len() as u64);
            header.set_cksum();
            archive.append(&header, content).unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn parses_public_github_links_into_fixed_archive_urls() {
        let root = parse_source("https://github.com/example/skills.git/", None).unwrap();
        assert_eq!(
            root.archive.as_str(),
            "https://codeload.github.com/example/skills/tar.gz/HEAD"
        );
        assert!(matches!(root.selection, Selection::All));
        let folder = parse_source(
            "https://github.com/example/skills/tree/release%2Fv2/skills/hello%20world",
            None,
        )
        .unwrap();
        assert_eq!(
            folder.archive.as_str(),
            "https://codeload.github.com/example/skills/tar.gz/release/v2"
        );
        assert!(matches!(folder.selection, Selection::Tree(path) if path == "skills/hello world"));
        let file = parse_source(
            "https://github.com/example/skills/blob/a1b2/SKILL.md#L2",
            None,
        )
        .unwrap();
        assert!(matches!(file.selection, Selection::Exact(path) if path.is_empty()));
        let explicit = parse_source(
            "https://github.com/example/skills/tree/main/examples",
            Some("skills/demo"),
        )
        .unwrap();
        assert!(matches!(explicit.selection, Selection::Exact(path) if path == "skills/demo"));
        for url in [
            "http://github.com/example/skills",
            "https://github.com.evil.test/example/skills",
            "https://pat@github.com/example/skills",
            "https://github.com/example/skills/tree/%2e%2e",
            "https://github.com/example/skills/tree/main/recipes%2Fdemo",
            "https://github.com/example/skills/blob/main/README.md",
        ] {
            assert!(parse_source(url, None).is_err(), "{url}");
        }
    }

    #[test]
    fn discovers_only_the_skill_and_preserves_its_files() {
        let file = EntryType::Regular;
        let bytes = fixture(&[
            (
                b"pax_global_header",
                EntryType::XGlobalHeader,
                b"13 comment=x\n",
            ),
            (b"repo-HEAD/", EntryType::Directory, b""),
            (b"repo-HEAD/extras/link", EntryType::Symlink, b""),
            (b"repo-HEAD/extras/raw-\xff", file, b"unrelated"),
            (b"repo-HEAD/recipes/demo/SKILL.md", file, b"# Demo"),
            (
                b"repo-HEAD/pax_header",
                EntryType::XHeader,
                b"47 path=repo-HEAD/recipes/demo/docs/example.md\n",
            ),
            (b"repo-HEAD/placeholder", file, b"An example"),
            (b"repo-HEAD/recipes/demo/docs/", EntryType::Directory, b""),
        ]);
        let GithubSkill::Ready { path, bundle } =
            import_archive(bytes.as_slice(), "repo", &Selection::All, None).unwrap()
        else {
            panic!()
        };
        assert_eq!(path, "recipes/demo");
        assert_eq!(bundle.id(), "demo");
        let profile = tempfile::tempdir().unwrap();
        let mut workspace = crate::profile::Profile::isolated(profile.path().to_path_buf())
            .unwrap()
            .start(None, "Cedar", None, None)
            .unwrap();
        workspace.import_skill(&bundle).unwrap();
        let files = workspace.skill_files("demo", true).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(workspace.document(&files[0]).unwrap().text, "# Demo");
        assert_eq!(workspace.document(&files[1]).unwrap().text, "An example");
    }

    #[test]
    fn reports_ambiguous_folders_and_selects_explicit_skills() {
        let bytes = fixture(&[
            (b"repo-HEAD/SKILL.md", EntryType::Regular, b"root"),
            (b"repo-HEAD/.gitignore", EntryType::Regular, b"build/"),
            (
                b"repo-HEAD/recipes/demo/SKILL.md",
                EntryType::Regular,
                b"demo",
            ),
            (
                b"repo-HEAD/recipes/demo/nested/SKILL.md",
                EntryType::Regular,
                b"nested",
            ),
        ]);
        let GithubSkill::Choose(paths) =
            import_archive(bytes.as_slice(), "repo", &Selection::All, None).unwrap()
        else {
            panic!()
        };
        assert_eq!(paths, [".", "recipes/demo", "recipes/demo/nested"]);
        let GithubSkill::Ready { path, bundle } = import_archive(
            bytes.as_slice(),
            "repo",
            &Selection::Exact(String::new()),
            None,
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(bundle.id(), "repo");
        assert_eq!(path, ".");
        let GithubSkill::Ready { path, bundle } = import_archive(
            bytes.as_slice(),
            "repo",
            &Selection::Tree("recipes/demo".into()),
            Some("Local name"),
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(path, "recipes/demo");
        assert_eq!(bundle.id(), "local-name");
    }

    #[test]
    fn rejects_unsafe_and_conflicting_skill_paths() {
        let file = EntryType::Regular;
        let cases: &[(&[u8], EntryType, &str)] = &[
            (b"repo-HEAD/recipes/demo/../escape", file, "unsafe path"),
            (b"repo-HEAD/recipes/demo\\escape", file, "unsafe path"),
            (b"repo-HEAD/recipes/demo/C:escape", file, "unsafe path"),
            (b"repo-HEAD/recipes/demo/invalid-\xff", file, "unsafe path"),
            (b"repo-HEAD/recipes/demo/skILL.md", file, "conflict"),
            (b"repo-HEAD/recipes/demo/SKILL.md", file, "conflict"),
            (b"repo-HEAD/recipes/demo/docs/other.md", file, "conflict"),
            (b"repo-HEAD/recipes/demo/Docs", file, "conflict"),
            (b"repo-HEAD/recipes/Demo/other.md", file, "conflict"),
            (
                b"repo-HEAD/recipes/demo/link",
                EntryType::Symlink,
                "special file",
            ),
            (
                b"repo-HEAD/recipes/demo/link",
                EntryType::Link,
                "special file",
            ),
            (
                b"repo-HEAD/recipes/demo/pipe",
                EntryType::Fifo,
                "special file",
            ),
            (b"repo-HEAD/recipes", EntryType::Symlink, "in the way"),
        ];
        for &(path, kind, expected) in cases {
            let bytes = fixture(&[
                (b"repo-HEAD/recipes/demo/SKILL.md", file, b"demo"),
                (b"repo-HEAD/recipes/demo/Docs/example.md", file, b"example"),
                (path, kind, b""),
            ]);
            let error = import_archive(bytes.as_slice(), "repo", &Selection::All, None)
                .err()
                .unwrap();
            assert!(
                error.to_string().contains(expected),
                "{path:?} produced {error}"
            );
        }
    }
}
