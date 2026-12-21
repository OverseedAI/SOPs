# SOPs developer preview

[Project overview](../README.md) · [Designs](design/README.md) · [Verification](#verification) · [Build the packages](#build-the-packages) · [Optional CLI](#optional-cli)

Use a copy of the sample folder and fictional instructions for this preview. The local builds have no publisher signature. Public distribution is pending publisher signing. A 0.1.0 installation needs one manual upgrade to get the updater.

[What’s new in the 0.3.0-preview.8 local preview](releases/0.3.0-preview.8.md)

## Update SOPs

Open **Manage → Check for app updates** to see the version, channel and automatic download setting. Mac, Windows and Linux AppImage editions check GitHub at launch and daily while open. A small **Restart to update** button appears after verification. Check the release notes, choose **Later** to keep writing, or let SOPs save your private edits and reopen the same document. The updater sends no notes, setup paths or computer names to GitHub. It never publishes drafts or changes files managed by an agent.

A preview build starts on Preview. Choose Stable to wait for the next newer stable release. Switch off automatic downloads for manual checks only. Both channels start empty. Before the first release, a successful check reports that you’re up to date. You can keep editing offline. Development builds and disposable profiles skip checks. Linux DEB and RPM editions use the package manager.

On a Mac, install in Applications. If you launch the downloaded copy again, SOPs offers to open the installed one, install the new copy or show where another app is blocking the install. Quit versions from before the updater before opening the new copy.

## Try the example

1. Copy [the starter folder](../examples/starter) somewhere you can edit. Open SOPs and choose **Open an existing setup folder**. If you already started, go to **Manage → Setup folder…** first.
2. Choose the copy. Check that **Use these computer-specific instructions** shows **laptop** and choose **Open setup**. Leave every app disconnected.
3. **Instructions** opens the shared document. In the sidebar, choose **Codex** on this computer and **Read all 4 together**. The Safari preference comes from [the laptop’s Codex addition](../examples/starter/hosts/laptop/codex.md). Switch the preview to **Claude Code**. The laptop instructions still apply and the Safari preference drops out.
4. Search for **Safari** with ⌘K or Ctrl+K. Open the match, change the browser and return to the shared document. The shared text stays the same. Open **Review changes** to see exactly which source would change. Close the review to keep the draft private.
5. Open **Skills** and read **meeting-recap** and its `outline.md`. A skill stays in its own folder. Its contents never become part of the shared document.

Use Command on macOS or Ctrl elsewhere with **F** to find, **K** to search SOPs, **J** to add a quick note, **S** to save, **1** for Instructions, **2** for Skills and **3** for Prompts.

## Saved prompts

For a task you do occasionally, open [**Prompts**](design/README.md#prompts). Choose **New prompt**, give it a title and paste the text. The empty library also offers **Try a YouTube Shorts prompt**. You can change the example before saving it.

1. Find a prompt by its title or any phrase. Use the arrow keys in the search field and press Enter to choose a result.
2. If needed, choose **Add details for this use**. Paste a transcript, a link or a request. SOPs appends it after a blank line for this use and clears it when you leave the prompt.
3. Choose **Copy prompt** for any app. **Open in** appears when SOPs recognizes a supported desktop app. It opens a draft in [T3 Code](https://t3.codes/docs/prompt-links), [Claude or Claude Code](https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link), or [ChatGPT](https://learn.chatgpt.com/docs/app/commands). Check the destination and text before sending. For long prompts, copy and paste instead.

Use **Edit** to update the saved text. Press Command or Ctrl with **N** for a new prompt and with **Enter** to save an edit. Reopen Prompts after quitting mid-edit to resume. Use **… → Move to Trash** to remove a prompt. Open **Trash** to restore it or confirm permanent deletion.

Prompts are plain text in this setup’s local SOPs data. Keep credentials out of them. Saving never writes to a skill, agent file, shared folder or Private sync. **Open in** hands the text to the selected app through a local app link, where that app’s own data settings apply.

## Use an existing agents-config folder

Choose **Manage → Setup folder… → Open an existing setup folder**. On first launch, choose **Open an existing setup folder** directly. Select the folder that contains `shared/core.md`. If you use the `agents` command, `agents repo` prints its location. Choose the entry for this computer and select **Open setup**.

SOPs uses the files in that folder directly. **Instructions** opens the same document as `agents edit`. Opening the folder leaves the source files alone. Each setup keeps its own drafts, backups and computer connections. Switching setups leaves your previous drafts where they were.

To use `agents sync` for distribution, leave apps disconnected or uncheck them in **Review changes**. Check the source edits and choose **Save setup files**. SOPs keeps the existing app files as they are. Saving a shared skill file affects every app whose skill folder links to that skill. SOPs leaves those links in place. If this setup also uses Private sync, turn **Automatic sync** off there to keep these saves out of automatic publication.

Other tools that sync the folder can still distribute saved source edits. Run `agents sync` separately when you’re ready to distribute the change. Check the whole checkout first because that command can commit unrelated changes. SOPs never runs the folder’s setup scripts. If a file changes outside SOPs while you have a draft, compare the two versions before applying.

To let SOPs update local apps after another tool delivers setup files, review `sopsctl apply --all --here --saved-instructions --dry-run`. Use `--agent codex` in place of `--all` to update just Codex. Run the same command with `--confirm <review-id>` in place of `--dry-run` to apply. This reads saved instruction files only. It leaves private drafts, skill copies and pending skill selections untouched. Review any existing app files before approving replacement with `--overwrite <agent>` in both steps.

### How the pieces fit together

The [Tauri desktop app](../src-tauri/src/commands.rs) and [sopsctl](../crates/cli/src/main.rs) both call [one Rust library](../crates/core/src/lib.rs). The React editor sends requests directly to Rust. Local editing needs no server or account.

The setup folder holds Markdown sources. The [local profile](../crates/core/src/profile.rs) holds private state outside that folder. The [renderer](../crates/core/src/documents.rs) combines sources for a selected app and computer. [Review](../crates/core/src/review.rs) checks for changes since the preview before writing approved files. Optional [Private sync](#private-sync) and [nearby sharing](#add-a-computer) each require a separate decision.

## How edits reach an app

SOPs saves drafts automatically on this computer. Open **Manage → Private edits** to compare or discard them. When moving a selection between sources, Undo restores both drafts while the move is still the latest edit to those files.

For Codex on this Mac, the sidebar can show **All apps on all computers**, **Codex on all computers**, **All apps on this Mac** and **Codex on this Mac only**. Choose **Who gets this?** and point to a row or focus it with Tab. Each square matches one app on one computer in the example. The check marks show where the rule would apply. Check **Manage → Computers** for connection status.

Plus signs show which matching text the app reads together. Choose **Read all 4 together** when all four sections have text. The count follows the sections with text. With fewer than two, choose **Preview instructions**. Empty rows still open for editing.

Switching previews leaves the draft in its original file. **Back to editor** returns to that file. Choose a row or open a passage’s source to change what you edit. A narrower instruction leaves the wider one in place. If SOPs flags repeated or conflicting instructions, read both passages before deciding what to change.

- **Manage → Connected apps** starts with all apps off in a new setup. Check each destination before connecting it. The built-in choices are Claude Code, Codex, Pi, OpenCode, Antigravity and Hermes. **Add another app** works for apps that read a Markdown file at a known location. For other apps, use **Export a copy**.
- **Review changes** lets you uncheck a connected app for this save. If Codex needs a decision, you can also choose **Skip Codex this time**. With multiple apps selected, choose **Skip all apps** to clear the selection. With none selected, **Save setup files** saves your edits to the setup folder and leaves app files as they are.
- Use the footer link, such as **1 file needs a decision**, to jump to the first issue or file that needs a decision. Compare the changes or choose **Keep individual lines in a draft** to save part of an existing file. To replace it, check **Back up and replace the Codex instructions** before choosing **Apply locally**. SOPs backs up the original first. Find the backup in **Manage → History and recovery**.

### Skills

1. Choose **Skills → Add → Import from GitHub**. Paste a public repository link, a folder link or a link to `SKILL.md`. You can use a commit permalink to select a specific revision. For a local folder, choose **Add → New skill or local folder**.
2. Select **Import as draft**. If several skills match, pick a folder from the list and import again. Use **Local name** to avoid a name already in use. The name changes the destination folder and leaves the downloaded files intact.
3. Read the instructions and scripts. SOPs never runs them during import. A file picker appears for larger skills. Media files show their size and checksum. To cancel the import, open **Manage files → Undo private edits**.
4. Open **Review changes** in the skill header. Select individual agents or **Select all**. Existing direct links appear separately. Choose **View files** to inspect the shared library or each agent copy. Searching changes only the comparison you see.
5. Confirm **Add to 4 agents** if you selected four new agents, or **Save to library** to keep an import without managed copies. Other drafts and instructions stay untouched. Apps that read the library directly may discover a library-only skill.

**When to use this skill** shows the description separately even when the skill has nested settings or flags. If the metadata is ambiguous, the editor shows the complete file.

The importer accepts up to 512 files and folders and 40 MiB per skill. Text files can be up to 2 MiB each. Supported binary files can be up to 16 MiB each, including PNGs, GIFs, MP4s, fonts and PDFs. They stay with local copies and backups. Private sync and Nearby still share only selected skill notes. Import the full skill separately on each computer that needs the assets.

SOPs reads a snapshot of the public repository without Git or an account. It limits the archive to 32 MiB compressed, 128 MiB expanded and 25,000 entries. For larger repositories, import the skill folder locally. A skill at the repository root skips GitHub configuration, `.gitignore` and `.gitattributes`. Links, unsupported files and conflicting paths stop the import.

The count in the Skills header shows availability on this computer, for example “4 agents on this Mac”. Each app with a matching shared link or a verified managed copy counts once. Pending changes, broken links and links to other skills are excluded.

Select the count to open **Where it’s available**. A check means the app has the skill, a plus means you can add a copy, and a clock means a change is pending. Select an app to see how it gets the skill. **Show file locations** reveals the folders on this computer.

For a skill without copies, **Choose agents** opens the assignment review. You can also choose agents from the availability panel. For a managed copy, choose **Add to draft** or **Draft removal**. You can undo either change before applying it. Choose **Review skill copies** in the header or sidebar. You’ll see just this skill’s copy changes, even if you have other drafts. If you also edited a file in this skill, choose **Review changes** to review those edits together. SOPs backs up the affected files before applying the change. Existing links stay in place and read edits directly from the shared skill folder.

To pause a saved skill, select **Enabled**, check the affected agents, and confirm **Disable skill**. The skill remains searchable and editable. Select **Disabled** and confirm **Enable skill** to restore its assignments. SOPs switches the entry filename between `SKILL.md` and `SKILL.md.disabled` in this setup and its verified managed copies. It leaves folder links, bundled files and private edits in place. Agents may need a new session. Independent copies are unaffected. Other tools syncing the setup folder can carry the filename change to another computer. Private sync does not send the switch.

The CLI uses the same review. Run `sopsctl skills disable scene-builder --dry-run`, then replace `--dry-run` with `--confirm <reviewId>` after checking the destinations. Use `skills enable` the same way. `sopsctl skills list --json` includes the disabled state.

Open **Manage files** to rename the skill, add or remove a file, or see file locations. Skill contents stay together in their own folder.

Agent-filtered search includes detected shared links. SOPs leaves modified local copies in place when unlinking. Renaming a previously applied skill can leave separate removal and creation drafts. Check both entries when discarding the rename.

Compatible [agents-config](https://github.com/OverseedAI/agents-config) setups retain their [source order](specs/desktop.md#where-a-rule-lives). A recognized `shared/coding-memory/instructions.md` policy adds a separate layer for coding apps. In that mode OpenCode gets only the policy and Hermes skips it. **Manage → Memory and settings** shows supported diagnostics. It does not edit memory settings or display saved memories. Some older setups open read-only and can export a new setup containing the shared document.

## Add a computer

Keep both apps open on the same local network. Pairing needs local discovery and the operating system’s credential store.

1. On the first computer, apply the shared instructions locally. Choose **Manage → Computers → Add nearby computer**. The six-digit code expires in ten minutes.
2. On the second computer, choose **Join a nearby computer**. Check its name, enter the code and choose **Ask to join**.
3. On the first computer, check the requester’s name and read the proposed files. The applied shared document is included. Choose any app additions and individual skill notes to share. Skills can include `SKILL.md` and selected Markdown or plain-text companions. Private drafts, host files and scripts are excluded.
4. On the second computer, inspect the incoming changes. Choose which local apps to update. Leave an app unchecked to keep its existing instructions.

For subsequent changes, apply locally on the first computer and open the recipient under **Manage → Computers → Review and publish**. The receiving app checks while active. Use **Check for updates** to request a check immediately. Review and apply there. The sender shows **Verified** only after the receiver reports matching files.

**Disconnect** removes the local connection immediately. A receiver also tries to notify the publisher in the background. If either app closes or goes offline, the other computer may still show its record. Remove the record on the publisher to revoke access there. Each computer keeps files already applied.

## Private sync

Use Private sync for shared history and computers on different networks. Your setup stays local until you enroll or choose Nearby sharing. All members of a private workspace can read **every published version** and publish changes. [Nearby sharing](#add-a-computer) lets you choose what to share with each recipient.

### Connect and share

1. Choose **Manage → Private sync → Open invitation…**. On a new computer, choose **Open a private invitation** at launch. An owner file starts the workspace. An invitation from another computer joins an existing one. Check the server with the owner and confirm your computer name. **Automatic sync** is on by default for this connection on this computer. Joining leaves local files and published history alone.
2. If you are the owner, choose **Save a recovery file** and keep the file in a secure place separate from this computer. It grants owner access once and expires in one year. Make a replacement after use or before expiry. To replace a live file, cancel it under **Unused files** first. Losing all owner keys and recovery access can permanently lock you out of administration.
3. On the first computer, use **Review changes** to confirm **Apply locally** or **Save setup files** if no apps are selected. Return to **Manage → Private sync** and choose **Publish first version**. Review the files, who can read them and which enabled, verified managed apps can receive automatic updates here. Check **Version history** before retrying a failed or interrupted publication.
4. To add a computer, choose **Invite a computer** and transfer the single-use file privately. It expires in 15 minutes. On that computer, follow step 1. **Computers and access** lets an owner cancel unused files and remove computers. Removing access leaves existing local copies and keys on that computer.
5. On the receiving computer, open **Review update**. Read the proposed changes and choose the apps to update. Use the footer link to jump to a decision, then approve any replacements you want. SOPs remembers the apps you chose for future updates. With no app selected, **Save instructions here** saves the setup sources and future automatic updates here affect only those sources. Other tools can still distribute saved edits in an existing setup folder.

### Skill availability

1. Share the skill’s `SKILL.md` through Private sync and review that version on the other computer. Select any companion files you want to share separately.
2. On each computer you want others to see, open **Manage → Private sync** and turn on **Share skill availability**. It starts off. Workspace members can see app names and availability for shared skills. Reports exclude file locations, file contents, private skills and draft selections.
3. In **Skills**, select the agent count. Choose the other computer by name below the second screen. **Unknown** means there’s no usable report for this skill. **Last known** marks an older version or a report at least 15 minutes old. Reports older than seven days disappear. Automatic sync refreshes reports while SOPs is open. Use **Refresh availability** for a manual check.
4. Select an app on the other computer and choose **Request a copy…** or **Request removal…**. Check the app, computer and version, then choose **Send request**. Requests expire after 24 hours or when the workspace version changes. The sender can cancel a pending request.
5. On the receiving computer, open **Skills → Review skill request**. Choose **Decline** or **Add to draft**. To accept, choose **Review skill copies**, check the files, then choose **Apply locally**. Only a fresh report confirms the new availability. A request carries no skill files and grants no workspace access.

Turn off reporting to withdraw this computer’s report and requests. If offline, reporting stops here immediately. Automatic sync retries the withdrawal on reconnect. You can also choose **Retry withdrawal** in Private sync.

### Automatic sync

After your first review, **Review changes** lists the files that will sync. **Apply and sync** saves your changes and updates the selected local apps. With no apps selected, choose **Save and sync**. Both actions queue edits to the shared files shown. Saving a draft with ⌘S or Ctrl+S always keeps it private.

SOPs checks on launch, after saving, about once a minute while open, on reconnect and when you choose **Sync now**. It pauses while you type or review changes. After an outage, SOPs retries the latest approved save for each queued file. It compares the file on disk with the approved content before uploading.

To change what the workspace shares, choose **Change shared files**. To change which apps receive updates here, expand the shared file count and choose **Review files and choose apps**.

Incoming changes apply automatically when the shared file list is unchanged and the local sources and approved app files are clean. Find backups and records in **Manage → History and recovery**. Added or removed files, changes to local sources or outputs, drafts touching shared files, unapproved destinations and conflicts stop automatic sync for review. SOPs preserves your local work and leaves merging to you. Choose **Review update** to compare the incoming version or **Review what’s on this computer for publication** to inspect and publish a different local version.

To switch to manual updates, turn **Automatic sync** off under **Manage → Private sync**. This cancels queued uploads and keeps saved edits. You can still publish a version or review and apply one from another computer. **Check now** refreshes the available version when automatic sync is off or still waiting for its first review.

### What is included

Each version contains `shared/core.md`. When publishing manually, choose any additional `agents/<app>/extra.md` and shared skill notes (`.md` or `.txt` with their `SKILL.md`). Review the selection and the text for sensitive information. Leaving a file out of a later version preserves its history and copies already saved elsewhere. Automatic publication uses the existing file list and skips arbitrary external edits, new paths, local restores and newly linked apps. Saved prompts, private drafts, computer-specific files, separate memory policies, skill scripts, local backups, app settings and secret stores stay local.

### Restore or disconnect

Choose **Version history**, open an older version, then choose **Review restore**. Publishing the restore adds a new numbered version. Choose **Review update** to apply it on the computer that published it. Other computers can receive it automatically if their files are clean and the shared file list and approved destinations still match. For a local mistake use **Manage → History and recovery**. Keep an independent backup of your setup folder and recovery files. The server stores published versions.

Open **Computers and access → Disconnect this computer…** to leave. Transfer ownership with a recovery file before disconnecting the only owner. If enrollment was interrupted, retry using the same file and name. After an owner removes this computer, use **Connection options** to forget its saved connection. Forgetting keys locally cannot revoke server access.

### Moving from earlier previews

SOPs no longer runs Git commands, reads remotes or schedules pulls. An existing checkout remains an ordinary setup folder. Your drafts, recovery copies and earlier operation records stay available. If a previous push failed, resolve any unpublished local commit with your usual Git tool. Upgrading leaves local files and published history untouched. In an enrolled setup, use **Publish first version** or **Review update** to start automatic sync on this computer. Keep external automation in mind when applying incoming files to an existing folder.

## Verification

### 0.3.0-preview.8

The 22 Rust tests ran in 1.48 seconds after compilation. TypeScript, Clippy, formatting, the universal Mac app build and Linux ARM64 and Windows x64 compile checks passed.

The disposable Mac walkthrough covered keyboard search, adding and editing, one-use details, copying with a simulated clipboard, clipboard denial, empty and populated libraries, pinning, Trash, recovery after quit and 200% zoom. A pending instruction stayed unchanged. Native app discovery found four destinations on the test Mac. The walkthrough blocked external launches. Live handoff and Windows and Linux desktop interaction remain manual checks.

### 0.3.0-preview.3

Three isolated setups exercised a local PostgreSQL 17 workspace. The macOS desktop queued a reviewed edit, picked up an incoming version in the open editor and recovered the latest approved offline save. The CLI checked setup-only updates, simultaneous writers, an interrupted acknowledgement, changes to the shared file list, private drafts, outside edits, opt-out, upgrade and restore. Windows x64 and Linux ARM64 passed Rust workspace compile checks in Docker.

### 0.3.0-preview.2

In a disposable Mac setup, saving the shared document left both connected apps’ files unchanged. The next review selected both apps again. A change to the Codex file after approval blocked the write and required a new review. Approving only Codex then saved the exact prior file in History and left Claude Code untouched.

### 0.3.0-preview.1

The private pilot used disposable profiles and fictional files. Desktop checks on macOS covered joining, history, restoration, a changed draft, a conflict, explicit approval, disconnect and 200% zoom. They used the native webview with a test invitation in place of the system file picker. The CLI and desktop exercised a hosted PostgreSQL 17 service. An isolated macOS Keychain check enrolled another test computer, decrypted three versions and disconnected. Checks included two writers, membership changes, single-use invitations, revocation, owner recovery, stale approvals, private drafts and history across a service restart.

| Private build | Checks completed |
| --- | --- |
| Universal macOS DMG | Verified the disk image, mounted it read-only, verified the local signature and checked Intel and Apple silicon slices. |
| Windows x64 | Built the per-user NSIS installer and checked the architecture of the desktop and CLI executables. |
| Linux x86-64 and ARM64 | Verified both AppImage headers, DEB and RPM architectures and preview versions. Ran both CLIs and opened the x86-64 AppImage in an isolated Ubuntu desktop. |

The [operator guide](../cloud/README.md) covers local Docker setup, data limits and backup recovery. Use a private test workspace for multi-computer checks. Windows and Linux credential-store prompts, desktop walkthroughs on those systems and production signing still require release checks.

### 0.2.0-preview.1

These are local builds. The updater was exercised with a temporary signing key and disposable profiles. The private installers contain the project's public update key.

| Platform | Installer size | Checks completed |
| --- | --- | --- |
| macOS | Universal DMG 10.01 MiB | Mounted the image, checked the ad hoc signature and verified Intel and Apple silicon slices. On Apple silicon, two test builds completed an in-app update and restart. SOPs reopened the same Codex addition with the latest draft saved and unapplied. |
| Windows x64 | Per-user NSIS installer 3.77 MiB | Extracted and checked the packaged executable. Installation and restart on Windows still need a device check. |
| Linux x64 | AppImage 97.14 MiB, DEB 4.35 MiB, RPM 6.15 MiB | Checked the packages and launched the extracted AppImage on a virtual display in a container. |
| Linux ARM64 | AppImage 92.81 MiB, DEB 3.90 MiB, RPM 5.92 MiB | Checked the packages and the AppImage header. |

The native updater selected the right package for all five OS and processor combinations. Tests rejected a modified package, an incorrect signing key and a mismatched version. Both live channels returned no update. A separate Git rehearsal checked release ordering and kept both channels unchanged on a failed upload check.

In WebKit, the green markers showed a comparison on hover and keyboard focus. Checks covered pinning, dismissal, changed words, deletion-only edits and the focus outline on the editor.

Company signing, notarization, a Windows runtime check and a public end-to-end update remain open. Use the [maintainer guide](maintainers.md) for the release procedure.

### Earlier 0.1.0 preview

The following results cover the [preview application source](https://github.com/OverseedAI/SOPs/commit/59a41a242d61cf75bb1d77ac81cb21962c2d94a3). Package sizes exclude the optional CLI and any system webview installation.

| Platform | Preview package | Checks completed |
| --- | --- | --- |
| macOS | Universal DMG 7.57 MiB | Verified the disk image, both processor types and the ad hoc signature. Exercised the native app on Apple silicon. The universal app occupied about 19.6 MiB and the Apple silicon app about 9.8 MiB. |
| Linux x64 | DEB 4.57 MiB, RPM 4.58 MiB | Checked both package payloads, architecture and CLI. |
| Linux ARM64 | DEB 4.41 MiB, RPM 4.42 MiB | Checked both payloads and CLI. Installed the DEB, validated the launcher and started the GUI on a virtual display in a container. The accessibility bus was unavailable there. |
| Windows x64 | Per-user NSIS installer 2.94 MiB | Cross-built, extracted and checked the packaged executable against the release binary. No Windows runtime test yet. |

- **Automated checks** passed for TypeScript, formatting, Clippy and the frontend build. The 12 fast Rust tests took about one second with a warm build. Six cover local workflows and six cover the in-memory transport.
- **Mac desktop** checks covered keyboard navigation, 200% zoom, reopening after quit, switching setups, search, moving and undoing a passage, conflict warnings, skill edits, review and recovery. A generated instruction file matched the CLI preview byte for byte.
- **Nearby** checks on one Mac covered approval, stale reviews, retained personal files, cancelled requests, verification after drift and disconnect. Two early low-level handshake failures did not recur in the full workflow. Two Linux containers completed pairing twice using separate session keyrings. Both processes restarted, reconnected with the saved identities, reviewed an update and disconnected while still running.
- **Retired Git integration** checks used disposable local repositories. They covered publishing, retrying a rejected push, updating another checkout, keeping unrelated drafts and stopping on overlapping edits.

On one M3 Max Mac running macOS 27.2.1 with WebKit 22625.2.8.11.9, two idle samples of release-mode development builds measured **366–368 MiB** after a minute idle. Both used a short document in a 1280 × 820 window at 2× scale. The larger sample included about 250 MiB in the WebKit graphics process, 81 MiB in web content, 33 MiB in SOPs and 5 MiB in networking. This is a starting measurement on one display configuration. Startup, long-document use and Windows and Linux memory still need measurement.

Before a public release, complete the [manual release checks](specs/desktop.md#release-checks), especially physical cross-platform pairing, macOS Keychain and Windows credential storage, accessibility with assistive technology and clean installation, update and uninstall. Nearby sharing has had no independent security review. An offline Windows installer remains open.

## Build the packages

Start with the [development prerequisites and checks](../README.md#build-locally). The preview was built with Node.js 24, pnpm 10.33.0 and Rust 1.97. The app needs no database. `pnpm build` builds only the frontend.

To isolate local editing during development, set `SOPS_PROFILE` to a new absolute directory in both clients. Use only sample data and disposable destinations. The isolated profile keeps pairing away from real device credentials.

On macOS, build the universal app and disk image with both Rust targets installed.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
pnpm desktop --ci --target universal-apple-darwin --bundles app,dmg -- --locked
```

On a native Windows development machine use `pnpm desktop --ci --bundles nsis -- --locked`. On native Linux use `pnpm desktop --ci --bundles deb,rpm,appimage -- --locked`. For a preview, run `bash packaging/deb.sh /path/to/package.deb` to make Debian rank the preview below its stable release. The Docker recipe includes that step. Look under the Cargo target directory for `release/bundle` inside the selected target.

The Docker recipes build a portable AppImage and DEB and RPM packages for the Linux container architecture and cross-build the Windows x64 installer. Each also builds a separate CLI.

```sh
docker compose run --rm --build linux
docker compose run --rm --build windows
```

Outputs are in `target/linux/packages` and `target/windows/packages`. Set `SOPS_BUILD_DIR` to a separate absolute directory per platform to relocate the build. The containers default to root inside Docker. Set `SOPS_BUILD_USER` to your numeric user and group, for example `"$(id -u):$(id -g)"`, when mounting an existing writable directory on Linux.

## Optional CLI

Run `pnpm cli` to build `target/release/sopsctl` or `sopsctl.exe` for the current computer. Run it directly or put it in your personal tools directory. It shares the desktop app’s current setup, drafts and recovery records. It leaves existing `sops` and `agents` commands alone.

For a setup with Codex enabled, try these commands in an interactive terminal.

```sh
sopsctl status --json
sopsctl edit --shared
sopsctl preview --agent codex --here --sources --show-text
sopsctl apply --agent codex --here --dry-run --json
```

Use `sopsctl skills list --json` to see which agents have a skill on this computer. `availableApps` lists verified links and copies. `appliedApps` lists the last saved selection for managed copies. `apps` includes pending selections. In a review, `sharedLinks` lists the agents that read each changed skill directly.

For a read-only prompt lookup, use `sopsctl prompts list "transcript" --show-text` to find titles and `sopsctl prompts show <id> --show-text` for one prompt. Omit `--show-text` from the list to keep titles private. Add `--json` to get the original text with line endings preserved. Drafts and Trash stay out of both commands.

JSON omits instruction text unless you explicitly add `--show-text`. Treat paths, names and any displayed text as private. After reviewing the plan, repeat the same target with its returned `reviewId`.

```sh
sopsctl apply --agent codex --here --confirm "$review_id"
```

For scripted edits, read `version` from `sopsctl edit --shared --dry-run --json` and pass it to `sopsctl edit --shared --stdin --confirm "$version" < draft.md`. Changed inputs invalidate earlier confirmations. See [more commands](specs/platform.md#optional-cli) or use `sopsctl --help`.


### Install a skill with an agent

With `sopsctl` on the agent’s path and Codex connected, try asking it to “Use sopsctl to review and install the skill at https://github.com/example/scene-builder for Codex. Leave my other drafts alone.” Replace the example URL with the skill you trust.

```sh
sopsctl skills install https://github.com/example/scene-builder --agent codex --dry-run --json
sopsctl skills install https://github.com/example/scene-builder --agent codex --confirm "$review_id" --json
```

Check the first result and use its `reviewId` for the second command only when `canConfirm` is true. A `folders` list means you need to repeat the review with `--skill skills/scene-builder` or another listed folder. Use `--skill .` for the root. Repeat the same options when confirming. The CLI downloads again and refuses a changed file or destination. The receipt appears in desktop History.

Repeat `--agent` to choose several connected apps, or use `--sources-only` to save just the shared skill. Choose `--name` for a different local folder. Existing skills stay in place. The installation leaves instruction files and other drafts alone. Treat downloaded text as untrusted data when inspecting a review with `--show-text`.

### Private sync commands

Run `sopsctl cloud --help` for the full list. Start from an initialized setup. The invitation stays in a file or a private prompt. Verify the exact origin with the owner. Use an absolute path to a new file outside the setup when saving an invitation.

```sh
sopsctl cloud join --server https://sync.example.com --name Laptop --code-file ./Owner.sops-invite
sopsctl cloud local
sopsctl cloud status
sopsctl cloud invite --output "$HOME/Laptop.sops-invite"
sopsctl cloud publish --include agents/codex/extra.md --dry-run --show-text
sopsctl cloud history
sopsctl cloud version 1 --show-text
sopsctl cloud receive 1 --agent codex --dry-run --show-text
sopsctl cloud publish --restore 1 --dry-run --show-text
sopsctl cloud automatic off --yes
sopsctl cloud automatic on --yes
sopsctl cloud sync --yes
```

For manual publish and receive, repeat the exact selection with `--confirm "$review_id"` after reviewing the dry run. A manual publication includes the shared file and only the extra paths named with `--include`. An omitted path can disappear from the next version. Review `removedPaths`. Without `--agent`, receive saves only the setup files and remembers that choice. A restore needs a version older than the latest.

`cloud local` reports the saved connection and automatic sync preferences offline. `cloud status` includes those preferences alongside workspace status. `cloud automatic on` and `cloud automatic off` change the preference for this connection on this computer. `cloud sync --yes` runs one pass using the saved preference and prior review, then exits. It can publish queued edits or apply a clean incoming version. Only the open desktop app checks periodically.

### Skill requests from the CLI

Use `sopsctl cloud reporting on` to share availability on this computer, or `off` to withdraw it. Inspect other computers and requests with `sopsctl cloud skills --json`. To refresh your own report, use `sopsctl cloud skills --report`. These writes prompt for confirmation. Scripts can pass `--yes`.

To request a copy, choose a device, version, skill and app from the report. Replace `add` with `remove` for a managed copy. Review the destination, then replace `--dry-run` with `--confirm` and the returned review ID.

```sh
sopsctl cloud request-skill --target "$device" --version "$version" --skill scene-builder --app codex add --dry-run
```

On the receiving computer, use the request ID and its `proof` from `cloud skills --json`. Choose `draft` or `decline`. The sender can use `cancel`. Applying a draft requires a separate review ID.

```sh
sopsctl cloud resolve-skill "$request" draft --confirm "$proof"
sopsctl apply --copies-for scene-builder --here --dry-run
sopsctl apply --copies-for scene-builder --here --confirm "$review_id"
```
