# Desktop platform and command line

[Desktop spec](desktop.md) · [Setup walkthrough](../design/setup.md) · [Engineering rules](../../AGENTS.md)

The tables describe release targets. The [developer preview](../preview.md) lists the packages built and the checks completed so far.

## Decision

Use **Tauri 2 with Rust** for macOS, Windows and Linux. Build the editor with React and TypeScript. A single Rust library handles instructions, skills, prompts, previews, permissions, changes, backups, pairing and recovery. The desktop UI calls typed Rust operations directly. The optional CLI calls the same operations without loading a webview.

[Tauri uses the operating system’s webview](https://v2.tauri.app/reference/webview-versions/). This fits our small-download goal. [Electron includes Chromium and Node.js](https://www.electronjs.org/docs/latest/). Its consistent browser engine would be worth reconsidering if webview differences prevented accessible editing on a supported platform. Tauri still needs real measurements for memory and startup.

## Installation

Offer a recommended download for the detected system with a visible link to all builds. Publish tested operating system versions, processor types, download sizes and any additional runtime needs. Check compatibility before touching personal files.

| Desktop | Proposed distribution | What setup handles |
| --- | --- | --- |
| macOS | [Signed and notarized](https://v2.tauri.app/distribute/sign/macos/) [disk image](https://v2.tauri.app/distribute/dmg/) for Apple silicon and Intel | Drag SOPs to Applications. Use the system WebKit. |
| Windows | Signed [per-user installer](https://v2.tauri.app/distribute/windows-installer/) | Detect WebView2 and offer installation if missing. Make an offline installer available for computers without internet access. |
| Linux | [Debian](https://v2.tauri.app/distribute/debian/) and [RPM](https://v2.tauri.app/distribute/rpm/) packages for supported distributions | Let a graphical package manager resolve WebKitGTK and other dependencies. Offer [AppImage](https://v2.tauri.app/distribute/appimage/) as a portable option where tested. |

Ship the engine with the app. Local writing, preview, backup and pairing work without a shell, Git, a separate CLI, a developer toolchain or a cloud account. Allow a local document before any AI app is installed. Use native file pickers, keyboard conventions and per-user data locations.

### App updates

The macOS app, per-user Windows installer and Linux AppImage use signed Tauri updates. Offer one installer per platform and processor, with a universal disk image for Mac. When a Mac copy opens from a download or disk image, offer to install it in Applications, replace a verified older version or open a matching installed copy. Never silently replace a different app. Launching a second installed copy focuses the first window.

**Manage → Check for app updates** shows the current version. Check on launch and daily while open. Download quietly, show **Restart to update** only once the package and version have been verified, and allow **Later**. Show plain-text release notes. Keep a manual check, an off switch and Stable or Preview in **Update settings**. A preview installation starts on Preview. Preview also receives newer stable releases. Changing channels never downgrades the app. For DEB and RPM installations, explain how to update through the package manager.

Save the draft and wait for writes to finish before restarting. A failed save keeps the document open. Reopen the same source and preview target within the same setup. Updating the app never applies a draft, runs a Git operation or sends a file to a paired computer. Keep offline errors out of the editor. Show a retry when the user requests a check.

Test signed updates and rollback with a saved draft and previously connected computers. Preserve user files and backups on uninstall. Expose data removal as a separate, explicit action. Package the CLI separately for computers without a desktop, using the same engine version and data format.

## Local files

Keep drafts, recovery copies and device records in the per-user [application data directory](https://docs.rs/tauri/latest/tauri/path/struct.PathResolver.html#method.app_local_data_dir). Both clients resolve the same app identifier under the operating system’s local data folder. Use the OS resolver so redirected folders work.

| System | Local data folder before the app identifier |
| --- | --- |
| macOS | `~/Library/Application Support` |
| Windows | The Local AppData known folder, normally `%LOCALAPPDATA%` |
| Linux | `$XDG_DATA_HOME` or `~/.local/share` |

Store [saved prompts](desktop.md#saved-prompts), Trash and the unfinished edit in `prompts.json` under the active setup’s local data directory. This is a plain text file outside the setup’s source tree. Use the shared lock, check the library version and replace the file atomically. Exclude it from the renderer and all sharing operations.

For **Open in**, check the registered handler again at launch. Use only the known draft link for that app. Encode the body as a single query value. Reject likely credentials and oversized links without exposing the text in logs or errors. Keep the clipboard action independent of installed apps.

Keep a user-selected setup folder separate from this private state. Resolve each agent’s instruction file using its local integration or an explicit user selection. Never copy the sender’s absolute path to another computer. Check for path collisions, permission failures and links that escape the chosen destination. If there is no verified path, offer a file picker or export and leave the filesystem untouched until confirmed.

## Resource checks

Build the smallest useful starting screen. Load skill indexes, comparisons and history on demand. Watch only managed files. Stop discovery when pairing ends. Keep local-only work offline. Quitting the app ends its processes and nearby transfers. Any service scheduled to run while SOPs is closed requires separate opt-in and a visible off switch.

Measure a release build on each supported system using the same example configuration. Record the hardware, OS, webview version and sample size alongside each result.

- **Download and disk usage.** Record the installer and installed size separately. Include additional downloads required on a clean computer. Identify shared system components.
- **Startup.** Time launch to the first editable character, both cold and warm.
- **Idle.** After a minute with the editor open, record CPU and memory for the app and its webview processes. Use a platform-appropriate memory measure and avoid counting shared memory twice.
- **Working set.** Open a long document, search skills and preview a change. Record peak memory and what remains after closing the preview. Confirm the app stops on quit.

Use the first packaged build as the baseline. Compare subsequent builds on the same hardware. Investigate regressions before release. Keep these manual measurements out of the fast test suite.

## Private sync

Use the [Rust client](../../crates/core/src/cloud/mod.rs) for enrollment, encryption, review, publication and restore. A [Go service and PostgreSQL](../../cloud/README.md) store encrypted whole versions behind an invitation-only API. Local editing remains available while offline. Never route desktop setup or sharing through a shell, a Git remote or a mandatory account.

Keep the shared encryption key and a unique per-computer authorization secret in macOS Keychain, Windows Credential Manager or the Linux Secret Service. Require verified HTTPS. Fail closed when secure storage is unavailable. Disposable builds require an explicit `SOPS_PROFILE` folder. Only that mode permits separate fixture files and loopback HTTP.

Review the current version and audience before manual publication. A stale parent or changed membership invalidates a manual review. A restore appends a new version. Never silently delete omitted files on the receiving computer. Never treat private workspace access as evidence that an assistant has read a file. Keep the software updater and sync credentials independent.

Keep automatic sync state local to each connection and computer. Default it to on after enrollment. Joining or upgrading leaves local files and published history untouched until the first explicit review establishes the shared file set and approved local destinations. Queue confirmed edits to existing shared sources by content hash and verify the bytes from disk on retry. Incoming versions with the same file set can apply when local sources and approved destinations are clean. Stop on conflicts and preserve local work. Use the existing encrypted version API and PostgreSQL schema for automatic sync.

The desktop checks on launch, after a confirmed save, about once a minute while open, on reconnect and on **Sync now**. Pause background checks during editing, review and setup. Space out retries after repeated failures. The CLI runs one pass on request and exits. Switching off automatic sync clears the upload queue and preserves manual publication and review.

## Nearby computers

[Setup](desktop.md#add-a-computer) is a direct connection between two computers. No hosted relay is required. An invitation permits a request only. Discovery must never publish the code or any instructions. Use a maintained, reviewed implementation of a password-authenticated key exchange such as [SPAKE2](https://www.rfc-editor.org/rfc/rfc9382.html), mutual key confirmation, an authenticated encrypted channel and a limit on failed attempts. Do not design a custom protocol.

Bind approval to the requesting device’s key and the exact items shown. Store device keys in the OS credential store. Keep codes, keys and credentials out of logs, command arguments and configuration repositories. Explain missing local-network permission and provide a retry. If secure storage or verification fails, keep local editing available and stop pairing.

The publishing computer controls which items are shared. Each recipient controls application to its own files. Nearby approval never grants permission to run commands, edit another computer or forward access to a third device. Review incoming changes locally. A local draft or conflicting edit must survive an update. Disconnecting revokes future transfers. A connected computer can continue using the last copy it accepted while offline.

Share only reviewed instruction sources and explicitly selected skill files. Resolve paths locally for the receiving OS. Reject unsafe paths, escaping links and executable setup hooks. Transferring a skill never executes it. Report a computer as verified only after its own check confirms the revision and output.

## Optional CLI

The optional executable is **`sopsctl`**. Keep [`sops`](https://getsops.io/) and [`agents`](https://github.com/OverseedAI/agents-config) untouched. Offer command-line setup in advanced settings. Detect name conflicts and never replace an existing command. The app must work when the CLI is absent.

These examples use the preview CLI in an interactive terminal. For automation, see [how to confirm a reviewed change](../preview.md#optional-cli).

| Intent | Example |
| --- | --- |
| Inspect this computer without changing it | `sopsctl status` |
| List connected computers | `sopsctl computers list` |
| Review disabling a saved skill | `sopsctl skills disable scene-builder --dry-run --json` |
| Review re-enabling a skill | `sopsctl skills enable scene-builder --dry-run --json` |
| Review a GitHub skill for a connected app | `sopsctl skills install https://github.com/example/scene-builder --agent codex --dry-run --json` |
| Find a saved prompt by a phrase | `sopsctl prompts list "timecodes" --show-text` |
| Read a saved prompt | `sopsctl prompts show <id> --show-text` |
| Join using a private interactive prompt | `sopsctl computers join` |
| Edit shared instructions as a draft | `sopsctl edit --shared` |
| Edit only the Codex addition on this computer | `sopsctl edit --agent codex --here` |
| Preview the combined result and show each source | `sopsctl preview --agent codex --here --sources --show-text` |
| Review changes without writing | `sopsctl apply --agent codex --here --dry-run` |
| Review saved instructions for enabled apps while keeping drafts private | `sopsctl apply --all --here --saved-instructions --dry-run` |
| Confirm the reviewed change on this computer | `sopsctl apply --agent codex --here` |
| Inspect the connected private workspace and sync preference | `sopsctl cloud status` |
| Inspect the saved connection and sync preference offline | `sopsctl cloud local` |
| Turn automatic sync off here | `sopsctl cloud automatic off --yes` |
| Turn automatic sync back on here | `sopsctl cloud automatic on --yes` |
| Run one automatic sync pass | `sopsctl cloud sync --yes` |
| Review a private publication | `sopsctl cloud publish --include agents/codex/extra.md --dry-run` |
| Review a private update here | `sopsctl cloud receive 3 --agent codex --dry-run` |
| Inspect published history | `sopsctl cloud history` |
| Review a restore as a new version | `sopsctl cloud publish --restore 1 --dry-run` |
| List local recovery records | `sopsctl history` |

Make manual changes explicit about their destination. To replace a shared rule, edit its source or narrow its scope. Appending conflicting text cannot guarantee an override. Detect edits made in another editor or terminal and offer a comparison before overwriting them.

Both clients use the same drafts, locks, validation, file backups and history. A changed source invalidates a pending review. Support `--help`, predictable exit codes and redacted `--json` output for status and automation. In noninteractive use, reviewed writes require an explicit target and a matching reviewed change identifier. Changing the automatic sync preference or running a single pass requires `--yes` in noninteractive use. Never ask the user to paste a secret into a command.

## Existing configurations

Treat [agents-config](https://github.com/OverseedAI/agents-config) folders as data. Confirm the selected folder and computer. Read the manifest, validate paths and use supported capabilities only. Preserve the source order and compare generated output against known fixtures. Existing distribution tools operate independently. SOPs never runs Git on the folder.

Some versions of the external tool [sync on editor exit](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L734-L761) and [stage the whole checkout](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L798-L823). Even a preview can [prompt to register an unknown computer](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L163-L180). Never delegate Save or preview to a command with those side effects. If compatibility is uncertain, allow read-only inspection and export with a clear explanation.
