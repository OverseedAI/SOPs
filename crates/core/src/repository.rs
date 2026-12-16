use anyhow::{anyhow, bail, ensure, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GIT_FAILED: &str = "Git could not complete the repository operation.";
const REVIEW_AGAIN: &str = "The repository changed. Review the changes again.";
const UNSAFE_FILE: &str = "An approved path is unsupported or no longer matches the review.";
const REMOTE_FAILED: &str = "Git could not confirm access to the upstream branch.";

#[derive(Serialize, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Revision {
    pub head: String,
    pub upstream: String,
    pub branch: String,
    pub changed: Vec<String>,
    pub incoming: Vec<String>,
}

pub struct Publication {
    pub commit: String,
    pub pushed: bool,
}

struct Repository {
    root: PathBuf,
    scratch: tempfile::TempDir,
    filter_overrides: Vec<String>,
}

#[derive(PartialEq, Eq)]
struct Branch {
    name: String,
    tracking: String,
    remote: String,
    destination: String,
}

struct Status {
    changed: Vec<String>,
    staged: bool,
}

struct Entry {
    mode: String,
    oid: String,
}

struct IndexLock {
    path: PathBuf,
    file: Option<fs::File>,
    installed: bool,
}

impl IndexLock {
    fn acquire(index: &Path) -> Result<Self> {
        let mut path = index.as_os_str().to_os_string();
        path.push(".lock");
        let path = PathBuf::from(path);
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| anyhow!("Git is busy or its index is unavailable."))?;
        Ok(Self {
            path,
            file: Some(file),
            installed: false,
        })
    }

    fn prepare(&mut self, contents: &[u8]) -> Result<()> {
        let file = self.file.as_mut().ok_or_else(|| anyhow!(GIT_FAILED))?;
        file.write_all(contents)
            .and_then(|_| file.sync_all())
            .map_err(|_| anyhow!(GIT_FAILED))
    }

    fn install(mut self, index: &Path) -> Result<()> {
        drop(self.file.take());
        fs::rename(&self.path, index).map_err(|_| {
            anyhow!("The local commit was saved, but Git could not update its index.")
        })?;
        self.installed = true;
        Ok(())
    }
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.installed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Repository {
    fn open(root: &Path) -> Result<Self> {
        let root = root
            .canonicalize()
            .map_err(|_| anyhow!("The repository folder is unavailable."))?;
        let scratch = tempfile::tempdir().map_err(|_| anyhow!(GIT_FAILED))?;
        for name in ["config", "attributes"] {
            fs::File::create(scratch.path().join(name)).map_err(|_| anyhow!(GIT_FAILED))?;
        }
        let mut repository = Self {
            root,
            scratch,
            filter_overrides: Vec::new(),
        };
        let prefix = repository.git(&["rev-parse", "--show-prefix"])?;
        ensure!(
            line(&prefix)?.is_empty(),
            "Choose the root of the Git repository."
        );
        let worktree = repository.git(&["rev-parse", "--is-inside-work-tree"])?;
        ensure!(line(&worktree)? == "true", "Choose a Git working folder.");

        let config = repository.git(&["config", "--null", "--name-only", "--list"])?;
        let mut filters = BTreeSet::new();
        for key in fields(&config)? {
            let normalized = key.to_ascii_lowercase();
            ensure!(
                normalized != "extensions.partialclone"
                    && normalized != "core.alternaterefscommand"
                    && !(normalized.starts_with("remote.") && normalized.ends_with(".promisor")),
                "This repository uses Git features that are unsupported for private sync."
            );
            if let Some((driver, _)) = key
                .strip_prefix("filter.")
                .and_then(|key| key.rsplit_once('.'))
            {
                filters.insert(driver);
            }
        }
        for driver in filters {
            for setting in ["clean=", "smudge=", "process=", "required=false"] {
                repository
                    .filter_overrides
                    .push(format!("filter.{driver}.{setting}"));
            }
        }
        Ok(repository)
    }

    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command.current_dir(&self.root);
        for (key, _) in std::env::vars_os() {
            let normalized = key.to_string_lossy().to_ascii_uppercase();
            if normalized.starts_with("GIT_") || normalized == "SSH_ASKPASS" {
                command.env_remove(key);
            }
        }
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.scratch.path().join("config"))
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_LITERAL_PATHSPECS", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .args(["--no-pager", "-c"])
            .arg(path_setting("core.hooksPath=", self.scratch.path()))
            .arg("-c")
            .arg(path_setting(
                "core.attributesFile=",
                &self.scratch.path().join("attributes"),
            ));
        for setting in [
            "core.fsmonitor=false",
            "core.untrackedCache=false",
            "core.splitIndex=false",
            "core.autocrlf=false",
            "core.askPass=",
            "core.protectNTFS=true",
            "core.protectHFS=true",
            "credential.helper=",
            "diff.external=",
            "maintenance.auto=false",
            "gc.auto=0",
            "submodule.recurse=false",
            "core.sparseCheckout=false",
            "commit.gpgSign=false",
            "push.pushOption=",
            "protocol.allow=never",
            "protocol.file.allow=always",
            "protocol.https.allow=always",
            "protocol.ssh.allow=always",
            "http.followRedirects=false",
        ]
        .into_iter()
        .chain(self.filter_overrides.iter().map(String::as_str))
        {
            command.args(["-c", setting]);
        }
        command
    }

    fn git(&self, args: &[&str]) -> Result<Vec<u8>> {
        output(self.command().args(args))
    }

    fn commit_tree(&self, tree: &str, parent: &str) -> Result<String> {
        let mut command = self.command();
        for (setting, author, committer) in [
            ("user.name", "GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"),
            ("user.email", "GIT_AUTHOR_EMAIL", "GIT_COMMITTER_EMAIL"),
        ] {
            let value = self.git(&["config", "--get", setting]).or_else(|_| {
                let mut config = self.command();
                config
                    .env_remove("GIT_CONFIG_GLOBAL")
                    .args(["config", "--get", setting]);
                output(&mut config)
            });
            if let Ok(value) = value {
                let value = line(&value)?;
                command.env(author, value).env(committer, value);
            }
        }
        let commit = output(command.args([
            "commit-tree",
            tree,
            "-p",
            parent,
            "-m",
            "Publish reviewed instructions",
        ]))
        .map_err(|_| {
            anyhow!("Git could not create a commit. Check the repository’s commit identity.")
        })?;
        oid(&commit)
    }

    fn index_command(&self, index: &Path, args: &[&str]) -> Result<Vec<u8>> {
        output(self.command().env("GIT_INDEX_FILE", index).args(args))
    }

    fn branch(&self) -> Result<Branch> {
        let name = self
            .git(&["symbolic-ref", "--quiet", "HEAD"])
            .map_err(|_| anyhow!("Switch to a branch that tracks an upstream branch."))?;
        let name = line(&name)?.to_owned();
        ensure!(name.starts_with("refs/heads/"), "Switch to a local branch.");
        let info = self.git(&[
            "for-each-ref",
            "--format=%(refname)%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)",
            &name,
        ])?;
        let row = line(&info)?;
        let parts: Vec<_> = row.split('\0').collect();
        let [actual, tracking, remote, destination] = parts.as_slice() else {
            bail!("Set an upstream branch before using repository sync.");
        };
        ensure!(
            *actual == name
                && tracking.starts_with("refs/remotes/")
                && !remote.is_empty()
                && *remote != "."
                && destination.starts_with("refs/heads/"),
            "Set a remote upstream branch before using repository sync."
        );
        Ok(Branch {
            name,
            tracking: (*tracking).into(),
            remote: (*remote).into(),
            destination: (*destination).into(),
        })
    }

    fn commit_id(&self, reference: &str) -> Result<String> {
        let id = self.git(&[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ])?;
        oid(&id)
    }

    fn endpoint(&self, branch: &Branch) -> Result<String> {
        let fetch = self
            .git(&["remote", "get-url", "--", &branch.remote])
            .map_err(|_| anyhow!(REMOTE_FAILED))?;
        let push = self
            .git(&["remote", "get-url", "--push", "--", &branch.remote])
            .map_err(|_| anyhow!(REMOTE_FAILED))?;
        let endpoint = line(&fetch)?;
        ensure!(
            endpoint == line(&push)? && supported_endpoint(endpoint),
            "Use a single supported upstream address for repository sync."
        );
        Ok(endpoint.into())
    }

    fn remote_tip(&self, endpoint: &str, branch: &Branch) -> Result<String> {
        let result = self
            .git(&[
                "ls-remote",
                "--exit-code",
                "--refs",
                "--",
                endpoint,
                &branch.destination,
            ])
            .map_err(|_| anyhow!(REMOTE_FAILED))?;
        let (id, reference) = line(&result)?
            .split_once('\t')
            .ok_or_else(|| anyhow!(REMOTE_FAILED))?;
        ensure!(
            reference == branch.destination && valid_oid(id),
            REMOTE_FAILED
        );
        Ok(id.into())
    }

    fn fetch(&self, endpoint: &str, branch: &Branch) -> Result<()> {
        let target = format!("+{}:{}", branch.destination, branch.tracking);
        quiet(self.command().args([
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-prune",
            "--no-prune-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            "--",
            endpoint,
            &target,
        ]))
        .map_err(|_| anyhow!(REMOTE_FAILED))
    }

    fn push(&self, endpoint: &str, branch: &Branch, commit: &str, upstream: &str) -> Result<()> {
        let target = format!("{commit}:{}", branch.destination);
        quiet(self.command().args([
            "push",
            "--quiet",
            "--no-follow-tags",
            "--no-signed",
            "--no-recurse-submodules",
            "--no-verify",
            "--",
            endpoint,
            &target,
        ]))
        .map_err(|_| anyhow!("Git could not push the saved local commit."))?;
        let _ = quiet(
            self.command()
                .args(["update-ref", &branch.tracking, commit, upstream]),
        );
        Ok(())
    }

    fn git_path(&self, name: &str) -> Result<PathBuf> {
        let path = self.git(&["rev-parse", "--git-path", name])?;
        Ok(self.root.join(line(&path)?))
    }

    fn status(&self) -> Result<Status> {
        let records = self.git(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--ignore-submodules=dirty",
        ])?;
        let mut changed = BTreeSet::new();
        let mut staged = false;
        for record in fields(&records)? {
            let bytes = record.as_bytes();
            ensure!(bytes.len() > 3 && bytes[2] == b' ', GIT_FAILED);
            staged |= !matches!(bytes[0], b' ' | b'?');
            changed.insert(
                record
                    .get(3..)
                    .ok_or_else(|| anyhow!(GIT_FAILED))?
                    .to_owned(),
            );
        }
        Ok(Status {
            changed: changed.into_iter().collect(),
            staged,
        })
    }

    fn check_mutation(&self) -> Result<()> {
        for marker in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
            "BISECT_START",
        ] {
            ensure!(
                matches!(fs::symlink_metadata(self.git_path(marker)?), Err(error) if error.kind() == std::io::ErrorKind::NotFound),
                "Finish the Git operation already in progress before syncing."
            );
        }
        let entries = self.git(&["ls-files", "-v", "--stage", "-z"])?;
        ensure!(
            fields(&entries)?
                .iter()
                .all(|entry| entry.starts_with("H ") && !entry.starts_with("H 160000 ")),
            "This Git index uses entries that repository sync cannot safely update."
        );
        Ok(())
    }

    fn diff_paths(&self, base: &str, target: &str) -> Result<Vec<String>> {
        let paths = self.git(&[
            "diff-tree",
            "-r",
            "--no-commit-id",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            base,
            target,
            "--",
        ])?;
        let mut paths: Vec<_> = fields(&paths)?.into_iter().map(str::to_owned).collect();
        paths.sort();
        Ok(paths)
    }

    fn entry(&self, rev: &str, relative: &str) -> Result<Option<Entry>> {
        let result = self.git(&["ls-tree", "-z", "--full-tree", rev, "--", relative])?;
        let records = fields(&result)?;
        let [record] = records.as_slice() else {
            ensure!(records.is_empty(), UNSAFE_FILE);
            return Ok(None);
        };
        let (header, path) = record.split_once('\t').ok_or_else(|| anyhow!(GIT_FAILED))?;
        let columns: Vec<_> = header.split(' ').collect();
        let [mode @ ("100644" | "100755"), "blob", id] = columns.as_slice() else {
            bail!(UNSAFE_FILE);
        };
        ensure!(path == relative && valid_oid(id), UNSAFE_FILE);
        Ok(Some(Entry {
            mode: (*mode).into(),
            oid: (*id).into(),
        }))
    }

    fn content(&self, rev: &str, relative: &str) -> Result<Option<String>> {
        self.entry(rev, relative)?
            .map(|entry| {
                let bytes = self.git(&["cat-file", "blob", &entry.oid])?;
                String::from_utf8(bytes)
                    .map_err(|_| anyhow!("The repository file is not UTF-8 text."))
            })
            .transpose()
    }

    fn verify_attributes(&self, path: &str, contents: Option<&str>) -> Result<()> {
        let attrs = self.git(&[
            "check-attr",
            "-z",
            "filter",
            "text",
            "eol",
            "ident",
            "working-tree-encoding",
            "--",
            path,
        ])?;
        let values = fields(&attrs)?;
        ensure!(
            values.len() == 15
                && values.chunks_exact(3).all(|attr| {
                    matches!(attr[2], "unspecified" | "unset")
                        || (attr[1] == "text"
                            && matches!(attr[2], "auto" | "set")
                            && contents.is_none_or(|value| !value.contains("\r\n")))
                }),
            "An approved file uses unsupported Git checkout rules."
        );
        Ok(())
    }

    fn verify_worktree_file(
        &self,
        relative: &str,
        expected: Option<&str>,
        mode: &str,
    ) -> Result<()> {
        let mut path = self.root.clone();
        let parts: Vec<_> = relative.split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if index + 1 < parts.len() && metadata.is_dir() => (),
                Ok(metadata) if index + 1 == parts.len() && metadata.is_file() => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        ensure!(
                            (metadata.permissions().mode() & 0o100 != 0) == (mode == "100755"),
                            UNSAFE_FILE
                        );
                    }
                    #[cfg(not(unix))]
                    let _ = mode;
                    let bytes = fs::read(&path).map_err(|_| anyhow!(UNSAFE_FILE))?;
                    ensure!(
                        expected.is_some_and(|value| value.as_bytes() == bytes),
                        UNSAFE_FILE
                    );
                    return Ok(());
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::NotFound && expected.is_none() =>
                {
                    return Ok(())
                }
                _ => bail!(UNSAFE_FILE),
            }
        }
        bail!(UNSAFE_FILE)
    }
}

fn output(command: &mut Command) -> Result<Vec<u8>> {
    let result = command
        .output()
        .map_err(|_| anyhow!("Git is unavailable or could not start."))?;
    ensure!(result.status.success(), GIT_FAILED);
    Ok(result.stdout)
}

fn quiet(command: &mut Command) -> Result<()> {
    let status = command
        .stdout(Stdio::null())
        .status()
        .map_err(|_| anyhow!("Git is unavailable or could not start."))?;
    ensure!(status.success(), GIT_FAILED);
    Ok(())
}

fn path_setting(prefix: &str, path: &Path) -> OsString {
    let mut value = OsString::from(prefix);
    value.push(path);
    value
}

fn line(bytes: &[u8]) -> Result<&str> {
    let value = std::str::from_utf8(bytes).map_err(|_| anyhow!(GIT_FAILED))?;
    let value = value
        .strip_suffix('\n')
        .ok_or_else(|| anyhow!(GIT_FAILED))?;
    ensure!(!value.contains(['\n', '\r']), GIT_FAILED);
    Ok(value)
}

fn fields(bytes: &[u8]) -> Result<Vec<&str>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let value =
        std::str::from_utf8(bytes).map_err(|_| anyhow!("A Git path or setting is not UTF-8."))?;
    let value = value
        .strip_suffix('\0')
        .ok_or_else(|| anyhow!(GIT_FAILED))?;
    Ok(value.split('\0').collect())
}

fn valid_oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn oid(bytes: &[u8]) -> Result<String> {
    let value = line(bytes)?;
    ensure!(valid_oid(value), GIT_FAILED);
    Ok(value.to_owned())
}

fn supported_endpoint(value: &str) -> bool {
    if value.is_empty()
        || value.starts_with('-')
        || value.contains("::")
        || value.chars().any(char::is_control)
    {
        return false;
    }
    if let Some(rest) = value.strip_prefix("https://") {
        return rest
            .split('/')
            .next()
            .is_some_and(|authority| !authority.is_empty() && !authority.contains('@'))
            && !value.contains(['?', '#']);
    }
    if value.starts_with("ssh://") || value.starts_with("file://") || Path::new(value).is_absolute()
    {
        return true;
    }
    !value.contains("://")
        && (!value.contains(':')
            || value.split_once(':').is_some_and(|(host, _)| {
                !host.contains(['/', '\\', ' ']) && !host.starts_with('-')
            }))
}

fn safe_path(relative: &str) -> Result<()> {
    crate::storage::validate_relative(relative).map_err(|_| anyhow!(UNSAFE_FILE))
}

fn snapshot(repository: &Repository, branch: &Branch) -> Result<Revision> {
    let head = repository.commit_id(&branch.name)?;
    let upstream = repository
        .commit_id(&branch.tracking)
        .map_err(|_| anyhow!("Fetch the upstream branch before using repository sync."))?;
    let common = repository
        .git(&["merge-base", &head, &upstream])
        .map_err(|_| anyhow!("The local and upstream branches have diverged."))?;
    let common = line(&common)?;
    ensure!(
        common == head || common == upstream,
        "The local and upstream branches have diverged."
    );
    let incoming = if common == head && head != upstream {
        repository.diff_paths(&head, &upstream)?
    } else {
        Vec::new()
    };
    Ok(Revision {
        head,
        upstream,
        branch: branch
            .name
            .strip_prefix("refs/heads/")
            .ok_or_else(|| anyhow!(GIT_FAILED))?
            .into(),
        changed: repository.status()?.changed,
        incoming,
    })
}

pub fn inspect(root: &Path, fetch: bool) -> Result<Revision> {
    let repository = Repository::open(root)?;
    let branch = repository.branch()?;
    if fetch {
        let endpoint = repository.endpoint(&branch)?;
        repository.fetch(&endpoint, &branch)?;
    }
    snapshot(&repository, &branch)
}

pub fn read_at(root: &Path, rev: &str, relative: &str) -> Result<Option<String>> {
    safe_path(relative)?;
    ensure!(valid_oid(rev), "Choose a reviewed Git revision.");
    let repository = Repository::open(root)?;
    let revision = repository.commit_id(rev)?;
    repository.content(&revision, relative)
}

fn reviewed_publish_status(
    repository: &Repository,
    branch: &Branch,
    expected: &Revision,
    approved: &BTreeMap<String, Option<String>>,
) -> Result<()> {
    ensure!(
        repository.branch()? == *branch
            && repository.commit_id("HEAD")? == expected.head
            && repository.commit_id(&branch.tracking)? == expected.upstream,
        REVIEW_AGAIN
    );
    let status = repository.status()?;
    let index_changes = repository.git(&[
        "diff",
        "--cached",
        "--ita-visible-in-index",
        "--name-only",
        "-z",
        "--no-ext-diff",
        "--no-textconv",
        "--",
    ])?;
    ensure!(
        !status.staged
            && index_changes.is_empty()
            && status
                .changed
                .iter()
                .all(|path| approved.contains_key(path)),
        "The repository contains staged files or changes outside the approval."
    );
    for (path, contents) in approved {
        let entry = repository.entry(&expected.head, path)?;
        let mode = entry.as_ref().map_or("100644", |entry| entry.mode.as_str());
        repository.verify_worktree_file(path, contents.as_deref(), mode)?;
    }
    Ok(())
}

pub fn publish(
    root: &Path,
    expected: &Revision,
    approved: &BTreeMap<String, Option<String>>,
) -> Result<Publication> {
    ensure!(
        !approved.is_empty(),
        "There are no approved changes to publish."
    );
    ensure!(
        expected.head == expected.upstream && expected.incoming.is_empty(),
        "Sync the branch before publishing reviewed changes."
    );
    ensure!(
        expected
            .changed
            .iter()
            .all(|path| approved.contains_key(path)),
        REVIEW_AGAIN
    );
    let repository = Repository::open(root)?;
    let branch = repository.branch()?;
    ensure!(
        branch.name == format!("refs/heads/{}", expected.branch),
        REVIEW_AGAIN
    );
    repository.check_mutation()?;
    for (path, contents) in approved {
        safe_path(path)?;
        repository.verify_attributes(path, contents.as_deref())?;
    }
    reviewed_publish_status(&repository, &branch, expected, approved)?;
    let endpoint = repository.endpoint(&branch)?;
    ensure!(
        repository.remote_tip(&endpoint, &branch)? == expected.upstream,
        REVIEW_AGAIN
    );

    let index = repository.git_path("index")?;
    let mut lock = IndexLock::acquire(&index)?;
    let staged = repository.scratch.path().join("index");
    repository.index_command(&staged, &["read-tree", &expected.head])?;
    for (path, contents) in approved {
        let base = repository.entry(&expected.head, path)?;
        if let Some(contents) = contents {
            let mut source = tempfile::tempfile_in(repository.scratch.path())
                .map_err(|_| anyhow!(GIT_FAILED))?;
            source
                .write_all(contents.as_bytes())
                .and_then(|_| source.seek(SeekFrom::Start(0)))
                .map_err(|_| anyhow!(GIT_FAILED))?;
            let hash = oid(&output(
                repository
                    .command()
                    .args(["hash-object", "-w", "--stdin"])
                    .stdin(source),
            )?)?;
            let mode = base.as_ref().map_or("100644", |entry| entry.mode.as_str());
            repository.index_command(
                &staged,
                &["update-index", "--add", "--cacheinfo", mode, &hash, path],
            )?;
        } else if base.is_some() {
            repository.index_command(&staged, &["update-index", "--force-remove", "--", path])?;
        }
    }
    let tree = oid(&repository.index_command(&staged, &["write-tree"])?)?;
    let previous_tree =
        oid(&repository.git(&["rev-parse", &format!("{}^{{tree}}", expected.head)])?)?;
    ensure!(
        tree != previous_tree,
        "There are no approved changes to publish."
    );
    let commit = repository.commit_tree(&tree, &expected.head)?;

    ensure!(
        repository.remote_tip(&endpoint, &branch)? == expected.upstream,
        REVIEW_AGAIN
    );
    reviewed_publish_status(&repository, &branch, expected, approved)?;
    let bytes = fs::read(staged).map_err(|_| anyhow!(GIT_FAILED))?;
    lock.prepare(&bytes)?;
    quiet(
        repository
            .command()
            .args(["update-ref", &branch.name, &commit, &expected.head]),
    )?;
    lock.install(&index)?;

    let pushed = retry_saved(&repository, &branch, &endpoint, &commit).is_ok();
    Ok(Publication { commit, pushed })
}

fn retry_saved(
    repository: &Repository,
    branch: &Branch,
    endpoint: &str,
    commit: &str,
) -> Result<()> {
    repository.check_mutation()?;
    let parents = repository.git(&["rev-list", "--parents", "-n", "1", commit, "--"])?;
    let ids: Vec<_> = line(&parents)?.split(' ').collect();
    let [tip, parent] = ids.as_slice() else {
        bail!("Only a single saved local commit can be retried.");
    };
    let upstream = repository.commit_id(&branch.tracking)?;
    ensure!(
        *tip == commit && (upstream == *parent || upstream == commit),
        REVIEW_AGAIN
    );
    let live = repository.remote_tip(endpoint, branch)?;
    ensure!(
        repository.branch()? == *branch
            && repository.commit_id("HEAD")? == commit
            && repository.commit_id(&branch.tracking)? == upstream
            && repository.status()?.changed.is_empty(),
        "The saved commit is no longer the only local change."
    );
    if live == commit {
        if upstream != commit {
            let _ = quiet(repository.command().args([
                "update-ref",
                &branch.tracking,
                commit,
                &upstream,
            ]));
        }
        return Ok(());
    }
    ensure!(live == *parent && upstream == *parent, REVIEW_AGAIN);
    repository.push(endpoint, branch, commit, &upstream)
}

pub fn retry_push(root: &Path, commit: &str) -> Result<()> {
    ensure!(valid_oid(commit), "Choose the saved local commit to retry.");
    let repository = Repository::open(root)?;
    let branch = repository.branch()?;
    ensure!(repository.commit_id("HEAD")? == commit, REVIEW_AGAIN);
    let endpoint = repository.endpoint(&branch)?;
    retry_saved(&repository, &branch, &endpoint, commit)
}

pub fn update(
    root: &Path,
    expected: &Revision,
    approved: &BTreeMap<String, Option<String>>,
) -> Result<()> {
    let repository = Repository::open(root)?;
    let branch = repository.branch()?;
    repository.check_mutation()?;
    ensure!(
        snapshot(&repository, &branch)? == *expected && expected.changed.is_empty(),
        REVIEW_AGAIN
    );
    let behind = expected.head != expected.upstream;
    if behind {
        let base = repository.git(&["merge-base", &expected.head, &expected.upstream])?;
        ensure!(
            line(&base)? == expected.head,
            "The local branch has unpublished commits."
        );
    }
    ensure!(expected.incoming.iter().eq(approved.keys()), REVIEW_AGAIN);
    for (path, contents) in approved {
        safe_path(path)?;
        let before_entry = repository.entry(&expected.head, path)?;
        let incoming_entry = repository.entry(&expected.upstream, path)?;
        let mode = before_entry
            .as_ref()
            .map_or("100644", |entry| entry.mode.as_str());
        ensure!(
            incoming_entry.is_none_or(|entry| entry.mode == mode),
            UNSAFE_FILE
        );
        repository.verify_attributes(path, contents.as_deref())?;
        let before = repository.content(&expected.head, path)?;
        let incoming = repository.content(&expected.upstream, path)?;
        ensure!(incoming.as_ref() == contents.as_ref(), UNSAFE_FILE);
        repository.verify_worktree_file(path, before.as_deref(), mode)?;
    }
    if !behind {
        return Ok(());
    }
    let endpoint = repository.endpoint(&branch)?;
    ensure!(
        repository.remote_tip(&endpoint, &branch)? == expected.upstream,
        REVIEW_AGAIN
    );
    ensure!(
        repository.branch()? == branch && snapshot(&repository, &branch)? == *expected,
        REVIEW_AGAIN
    );
    let mut command = repository.command();
    command.args(["-c", &format!("branch.{}.mergeOptions=", expected.branch)]);
    quiet(command.args([
        "merge",
        "--ff-only",
        "--quiet",
        "--no-stat",
        "--no-autostash",
        "--no-squash",
        "--no-overwrite-ignore",
        "--no-verify-signatures",
        "--no-gpg-sign",
        "--no-verify",
        &expected.upstream,
        "--",
    ]))
    .map_err(|_| anyhow!("Git could not safely update the working folder."))?;
    ensure!(
        repository.commit_id("HEAD")? == expected.upstream
            && repository.status()?.changed.is_empty(),
        "The Git update finished, but the resulting working folder needs review."
    );
    Ok(())
}
