# SOPs desktop feature spec

This spec describes the release goals. See the [developer preview guide](../preview.md) for implemented behavior, verification and remaining work.

Someone who has never opened a terminal should be able to install SOPs, write an instruction, see which apps will receive it and safely bring a second computer online. The desktop app is the primary product. The command line is optional.

[Setup screens](../design/setup.md) · [Editor screens](../design/README.md) · [Platform and CLI](platform.md) · [Delivery order](#delivery-order) · [Release checks](#release-checks)

## What people open the app to do

1. **[Edit shared instructions](../design/README.md#instructions).** Open the full shared document after setup. In an existing `agents-config` folder, that’s `shared/core.md`, the same file as `agents edit`. Start typing without first choosing an agent. Show the file’s audience even when the preview is closed.
2. **[Manage skills](../design/README.md#skills).** Keep a searchable library one click away. Edit each skill’s purpose, `SKILL.md` and supporting files together. Linking a skill makes it available without inserting its text into the shared file.
3. **[Customize one agent or computer](../design/README.md#one-agent-on-one-computer).** Open an addition in the same editor. The title, path and audience change together. Return to the shared draft in one click. Keep connections, computer status, memory and history under **Manage**.
4. **[Reuse an occasional prompt](../design/README.md#prompts).** Keep a request handy without installing a skill. Find it by a phrase, add details for one use and copy it or open an unsent draft.

## First launch

Offer a regular installer for [macOS, Windows and Linux](platform.md#installation). One download should get someone to the editor. Never ask them to install developer tools, type a command, edit a path or create a Git repository.

- **Start on this computer** opens a local Markdown document immediately. No account, network, installed agent or second computer is required. Keep an empty installation useful for writing and previewing.
- **Open a private invitation** connects a new setup to an invite-only workspace. Show the server address and editable computer name before making a request.
- **Join a nearby computer** starts [nearby pairing](../design/setup.md#add-a-second-computer). Keep this available after setup in **Manage → Computers**.
- **Open an existing setup folder** uses the system folder picker. Check the contents without running scripts. Show the recognized agents, existing instructions and any conflicts before importing.

Detect supported apps locally. Let the user confirm which ones to manage. If a file already contains personal instructions, leave it unchecked. Offer to compare, keep the original or bring selected passages into a draft. Do not copy an existing preference to every agent by default. Back up anything replaced and make the restore action easy to find.

## Add a computer

### Private sync

An owner can choose **Manage → Private sync → Invite a computer**. Explain that the one-use file expires in 15 minutes and grants read and publish access to the entire version history. Anyone with an unused invitation can join. Transfer it privately. The new computer can connect later while the first one is offline. Use **Open a private invitation** at launch or **Manage → Private sync → Open invitation…** from an existing setup. Show the origin before connecting and allow the user to cancel.

Default **Automatic sync** to on for each connection on each computer. Enrollment and upgrades from older previews leave local files and published history untouched. Offer **Publish first version** or **Review update** to establish the files and local app destinations for automatic sync. Let an owner see active computers, cancel outstanding invitations, issue a one-use owner recovery file and remove other computers. Disconnecting stops future access and leaves existing files in place. Warn before forgetting keys while disconnected. See the [pilot walkthrough](../preview.md#private-sync).

### Nearby sharing

1. **On the existing computer**, choose **Manage → Computers → Add nearby computer**. Show a single-use six-digit code and its expiry. Both apps must be open on the same local network.
2. **On the new computer**, choose **Join a nearby computer**. Enter or paste the code in one field. Show the proposed computer name and allow renaming. **Ask to join** sends a request.
3. **On the existing computer**, identify the requester and show exactly what it can receive, including future updates. Allow reading the published instructions before approval. Skills start unselected. Decline or approve the named computer. Send no content before approval.
4. **On the new computer**, preview each local change. Show which files will be created, changed or left alone. Apply only to the selected agents. Confirm success after reading back the result. On failure, offer a retry or restore without duplicate entries.

If the first computer has never shared anything, offer to review its current local instructions and approve the first shared version. No Git setup is required. A new computer can receive only approved content. Keep drafts, credentials, history, unrelated computer settings and unselected skill files out of the transfer. Let the sender inspect the actual text and files and flag likely secrets before sharing. Opening a skill never runs its scripts.

While both apps are open and reachable, offer new published versions of approved items for local review. Adding an agent, skill or wider scope needs fresh approval. A computer that was offline gets the latest approved version when it reconnects. Preserve local edits and compare any conflicts. Show the last verified result and when it was checked.

- **Wrong or expired code.** Keep the user on the same screen and explain how to get a new one. Cancel, expiry or use invalidates the old code.
- **Computer unavailable.** Explain that both apps must be open on the same network. Allow retry, local work or opening an existing setup folder. Never weaken verification to make discovery succeed.
- **Already connected.** Recognize the same device on retry. Identical display names alone never identify a device. Reconnecting a reinstalled computer requires fresh approval.
- **Leave without changes.** Cancel the pending connection, clear staged data and leave agent files untouched. Offer disconnect from either computer later. Disconnect stops future access and explains which copies remain on disk.

## Accessible by default

Use familiar words like “computer”, “app” and “instructions”. Show the audience in plain language. Keep file paths secondary and put technical details and command examples behind optional controls. Say what changed, what stayed untouched and what the user can do next. Always offer a way back without losing work.

Target [WCAG 2.2 AA](https://www.w3.org/TR/WCAG22/) for the interface. Support keyboard-only setup, visible focus, screen reader labels, announced status and errors, high contrast, reduced motion and 200% text zoom. Never require a mouse, a phone, color recognition or a countdown read aloud every second. Allow code paste and renewal.

## Where a rule lives

A rule is a sentence, list item or section in one Markdown file. Preserve headings, paragraphs, blank lines, comments, links, code blocks and ordering. There is no separate rule database.

**Only the generated copy combines the files.** An addition never changes the shared document. The [public CLI renderer](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L245-L256) reads the four sources below in order. It skips missing or empty optional files.

| Example | Source in the setup folder | Who receives it |
| --- | --- | --- |
| Run tests before pushing. | `shared/core.md` | All apps on all computers |
| Stay inside the workspace. | `agents/codex/extra.md` | Codex on all computers |
| Use the selected Xcode. | `hosts/laptop/host.md` | All apps on this Mac |
| Check web pages in Chrome. | `hosts/laptop/codex.md` | Codex on this Mac only |

Use the audience labels above for the four rows when [previewing Codex on this Mac](../design/README.md#combined-preview). Expand **Who gets this?** on first use without taking focus from the editor. Hovering or focusing a row updates a two-app, two-computer example. The squares in each row match the check marks in the example. Label it as an example even when a second computer is available. Codex on this Mac reads all four passages. Claude Code on this Mac reads the first and third. Codex on the other computer reads the first two, plus any additions for that computer. **Who gets this?** reopens the explanation.

The connected configuration determines the final result. Some setups add a managed coding memory policy after the shared document and send only that policy to OpenCode. The public CLI revision linked above has no such policy layer. Show exceptions next to the title when applicable. Calculate recipients by comparing generated output before and after an edit. Distinguish skipped targets from unknown installations.

Use plus signs to show which matching text the app reads together. With four nonempty sections, show **Read all 4 together**. Adjust the count as the number of nonempty sections changes. With fewer than two, use **Preview instructions**. Keep empty audience rows editable.

Selecting a preview only changes what you inspect. It keeps the edit destination and delivers no files. Opening a row changes what you edit. The read-only preview includes private edits and identifies each passage’s source. **Back to editor** returns to the original draft. Keep conflicts visible. A later passage does not automatically override an earlier one.

## Everyday behavior

- Open the shared file after setup. Restore selection, scroll and unsaved text when switching between documents. Jump to a heading or search the current document. Search across files on request. A result opens the matching text in its source.
- Keep quick capture as a shortcut. A shared note goes into **Quick notes** in `shared/core.md`, like `agents add`. A targeted note belongs only in its chosen file. Show the destination and affected audience before saving. Store each note once.
- A new addition starts empty with the intended audience visible. Never prefill it with inherited instructions. A scope change moves the original text in one reviewed patch. Do not silently widen its reach.
- Preserve private drafts across app restarts. Saving a draft keeps it local. **Review changes** offers **Apply locally**, **Save to library** or **Save setup files**, depending on the changes and selected apps. When a save will share edits, show the exact paths, link to **Private sync**, and label the action **Apply and sync** or **Save and sync**. Keep the separate publication review for first publication and manual publishing. Keep Nearby publication under **Manage → Computers**. Saving in SOPs must never invoke a CLI command that publishes changes.
- Preview reports expected content. Computer status reports what was last verified. A publication confirmation distinguishes the two. Supply technical detail on demand, and surface a blocker only where the user can fix it.
- Use ⌘F to find, ⌘K to search across sources and ⌘S to save a private draft. Use Ctrl on other platforms. Support keyboard navigation, visible focus and text labels for status. Escape dismisses a menu first. Enter in Markdown adds a new line.
- In instructions and skills, hover over a green change marker or focus it with Tab to compare **Before** with **Current**. Group adjacent edits, identify removed text even at the end of a file, and highlight changed words in short replacements. Clicking or tapping pins the comparison. Down Arrow focuses it. Escape closes it. Keep the selection and undo history intact.
- On narrow windows allow the preview to close without losing its selection. Keep **Show preview** and the audience beside the title. Wrap long paths. The text editor must remain usable at larger font sizes.

## A review from start to finish

This example uses Private sync. A local-only setup ends after applying to selected apps. Nearby sharing offers a separate review for each approved computer.

1. Add “Run tests before pushing” under **Testing** in shared instructions. Save the draft. No source or generated file changes.
2. Choose **Codex** and **This Mac** in the preview. Open the browser addition and return. The shared draft and cursor survive.
3. Choose **Read all 4 together** in this example with four sources containing text. Confirm the testing rule appears once. Switch to a different computer and confirm the laptop’s browser rule disappears.
4. Choose **Review changes**. Inspect the source and generated files. Choose **Apply locally**. This saves the source and the selected outputs.
5. Open **Manage → Private sync**. Choose **Publish first version**. Choose additions and review the files, audience and local app destinations before confirming.
6. On the other computer, choose **Review update**. Check conflicts and private drafts, then choose which local apps to update. You can save the sources with no apps selected.
7. Edit the shared testing rule again and confirm **Apply and sync** or **Save and sync**. With **Automatic sync** on, SOPs queues the confirmed edit and can apply the incoming version on the other computer when its files are clean and its destinations are approved. Check **History and recovery** there.

## Status details

Computer details show what is verified. A preview shows what would change. From a computer, inspect the combined instructions for an agent even when the pair has no dedicated source file.

| Evidence | What the user can do |
| --- | --- |
| External edit detected | Select individual additions. Start with only the affected agent on that machine. Allow separate destinations and preview any wider reach. |
| Draft saved | Inspect the source patch, continue editing or discard the draft without touching live files. |
| Applied here | Inspect local output. Indicate whether it differs from the published revision. |
| Published | Identify the latest available version and the version last matched locally. Show when a version needs review on this computer. |
| Verified nearby | Show when the nearby computer last reported that revision and matching outputs. |
| Unknown or unreachable | Show the last observation and when it was made. Preserve it separately from the current state. |

Review stays available when a blocking item prevents publication. Each blocker opens the exact unresolved change. Restoring a generated file saves a recoverable copy first and offers Undo. Selecting a wider scope always requires a deliberate choice.

## Release requirements

### Open an existing setup folder

- Treat [agents-config](https://github.com/OverseedAI/agents-config) folders as data. Offer a folder picker and preview the selected computer before opening. Never run setup scripts or Git. Leave external tools, automation and repositories untouched.
- Explain missing access, an unknown computer, an unfilled template or unsupported features separately. Offer to retry or work locally. Warn before saving into a folder another tool can distribute.
- Keep drafts, backup records and sync enrollment separate for each setup. Preserve older recovery records and identify any previously unpublished commit. Let the user handle that commit outside SOPs.
- When an older registry is detected, offer a read-only inventory and a proposed import. Compare same-name skills and preserve every original until the replacement is verified.

### Find and edit instructions

- Search text across allowed source layers and skills. Filter by agent, host and scope. Show matching rules with their scope. Reveal source lines and inheritance on request. Exclude secrets, private archives, conversation logs, Git internals and generated output from indexing.
- Quick capture identifies its source and shows the affected targets before saving. Make the exact path available on review under More options. Support creating, editing, moving and removing a rule, including undo of an unsaved move. A move must remove the old occurrence in the same patch.
- Offer rendered preview for any supported combination. Let a click on a paragraph open its source line. Use the real renderer and a verified source map. Label offline predictions as previews. Disable publication when the preview cannot be reproduced.
- Surface exact duplicates separately from potential contradictions. Flag competing rules for review with both excerpts and overlapping scopes. The user decides whether to keep, narrow or remove them. Never silently rewrite instructions. No remote model is required.
- Keep private drafts outside the setup folder until review. Support keyboard search, save, undo, navigation and recovery after closing. Show unsaved, saved locally and published states in words.

### Review and distribute

- In local review and restore, group skill files by skill and destination. Show counts for additions, updates and removals before opening a comparison. Keep app instructions, replacement decisions, direct links and copy settings visible separately. Show files outside known skill folders individually.
- Open **View files** to inspect one comparison at a time. Start with `SKILL.md` when present. Offer path search for more than five files. Filtering and expanding rows must leave the reviewed changes and approvals intact.
- Use **Save to library** when apps are selected and the only changes are local additions or edits to skill sources with no direct links, copy changes, retained folders or queued sync. Explain how to select app copies on a library-only import.
- In **Review changes**, uncheck a connected app to skip it for this save. When its instructions need a decision, offer **Skip Codex this time** for Codex and the corresponding action for other apps. Offer **Skip all apps** when multiple apps are selected. With no apps selected, **Save setup files** writes the reviewed sources and leaves app files as they are. This keeps existing app files in place for `agents sync`. Other tools that sync the setup folder can still distribute saved source edits.
- **Apply locally** writes reviewed sources and regenerates selected local files. Require explicit approval to back up and replace an app file that needs a decision. Ask for a fresh review if the approved file changes. Back up replaced files before writing and keep a receipt with changed paths, results and a timestamp.
- In local and incoming review, show a footer link when files need a decision or issues need resolving. Move focus to the first issue when there is one, or to the first file that needs a decision. Fold long runs of unchanged lines in comparisons and let the reader expand them. Clear a file’s approval when the user deselects its app.
- **Private sync** publishes a complete encrypted version of the applied shared file, selected app additions and selected text skill files. Show the names of connected computers and explain future invitee access. Show removed files separately. Removing a file from the next version preserves earlier history and local copies.
- Bind explicit publication approval to the reviewed files, workspace, current computer, connected computers and latest version. If any change, request a fresh review. If this computer has not applied the latest version, require acknowledgement before publishing a different local version. On first publication, disclose the already managed, enabled and verified app outputs that will be eligible for automatic sync here.
- **Review update** checks that the version is still current. Show differences and require separate approval for conflicting local sources or unrecognized generated files. Preserve private drafts. Remember the chosen apps and approved destinations for automatic sync, including an empty selection when saving only the setup sources.
- After the first review, queue eligible edits to already shared files by approved content hash when **Apply and sync** or **Save and sync** is confirmed. Retry from disk while the desktop is open, at launch, after saving, about once a minute, on reconnect and with **Sync now**. Keep private drafts, arbitrary external edits, host files, new paths, local restores and newly linked apps out of automatic publication.
- Apply incoming versions automatically only when the shared file set is unchanged and local sources and approved app destinations are clean. Back up replaced files and record the update in **History and recovery**. Stop for review on added or removed paths, local drift, drafts touching shared files, unapproved destinations or conflicts. Offer **Review update** and a separate publication review for a different local version. Leave merging to the user.
- Turning **Automatic sync** off in **Manage → Private sync** cancels queued uploads and preserves local edits. Manual publication and receive remain available.
- **Version history** opens full, read-only files. **Review restore** compares an earlier version against the latest. Confirm to publish a new version. The computer that publishes the restore must review the update separately. Other computers can apply it automatically if it meets the usual requirements. Preserve every prior version.
- **Computers** supports direct sharing with a chosen nearby recipient. Only share the approved scope and show when that computer last confirmed its files. Neither method grants remote write access.
- Preserve a manual edit to generated output before repair. Compare the last known render, live file and proposed render. Let users copy individual changes to source or restore from source after review. If the base is unknown, say so and offer a two-way diff.

### Manage skills

- **Skills → Add → Import from GitHub** accepts a public HTTPS repository, folder or `SKILL.md` link. Find skills by their `SKILL.md` file and offer a choice when several match. Download only on request. Use the same validation for a local folder. Reject unsafe paths, links, conflicting names and unsupported files before saving the draft. Never run downloaded scripts.
- Keep supported images, video, audio, fonts and PDFs with the skill in local drafts, managed copies, renames and recovery. Show size and checksum in place of editable text for these files. Keep the existing sharing rules for skill notes. In large skills use a file picker and load comparisons on demand.
- An [agent can install a skill](../preview.md#install-a-skill-with-an-agent) through the optional CLI. Bind approval to the reviewed files and selected local destinations. Preserve all other drafts, agent instructions and existing same-name skills.
- Inventory shared, host-specific, built-in, local-only, missing, broken and shadowed skills. Show where each resolves on disk. Open the instructions and inspect bundled scripts without running them.
- Show a wrapping **When to use this skill** field for a top-level description even with nested metadata, booleans or multiline values. Preserve other fields, comments and line endings. Show unrecognized metadata as plain text in the full editor.
- In a single skill review, show connected agents with skill folders, identify existing links separately and support **Select all**. Checking an agent assigns a managed copy. List additions and removals, then apply only the reviewed skill, its assignments and its bundled files. Preserve unrelated drafts and instruction files. New copies require an explicit selection. Keep setup-wide review for removals, renames and mixed edits.
- Show **Enabled** or **Disabled** on a saved skill. Review the change independently of drafts and show affected agents. Disabling changes the shared entry and verified managed entries to `SKILL.md.disabled`. Keep links, files and assignments. Never overwrite a conflicting file. Keep the skill searchable and editable while disabled, exclude it from active agent results and restore the original entry names on re-enable. The local switch does not publish a version.
- Keep the skill name and status visible. Show at most one line of the description beneath them, with an ellipsis when it overflows. Search the full name and description. Opening the skill shows its full text.
- Recognize existing app skill folder links to the exact shared skill, even when instruction management is off. Include detected links in agent-filtered search and keep link issues visible.
- The count in the Skills header shows availability on this computer, for example “4 agents on this Mac”. Each app with a matching shared link or a verified managed copy counts once. Pending changes, broken links and links to other skills are excluded.
- Select the count to open **Where it’s available**. Select a local app to see its shared link or managed copy. You can stage adding or removing an eligible managed copy in a local draft. Review and apply the draft to change app files. SOPs keeps external links intact. Saving edits to a shared skill updates the files those links point to.
- Open **Manage files** to rename the skill, add or remove a file, or see file locations. Skill contents stay together in their own folder. Keep file management separate from availability. Create or import a skill and preview affected links before renaming or removing it. Preserve a same-name local directory and offer a comparison before replacement. Make clear whether the action removes a shared skill or discards a draft.
- With Private sync, compare this computer with one other computer at a time. Availability comes from encrypted, timestamped reports about previously shared skills. Missing reports show **Unknown**. Stale reports are marked separately. You can request that another computer add or remove a managed copy. Review is required on that computer before any app files can change. The request carries no skill files, leaves workspace access intact and makes no file changes on its own.
- Keep **Share skill availability** off until explicitly enabled on each computer. Limit reports to app identifiers, display names and availability for approved skills whose applied `SKILL.md` still matches. Never include paths, contents or draft selections. Label reports from earlier versions or at least 15 minutes old **Last known**. Hide reports after seven days. Expire reports and requests in open windows even when offline.
- Bind requests to the current version and expire them after 24 hours. Target computers can decline or stage a change. A review alone never marks an app available. When the selected skill only has copy changes, offer **Review skill copies** in the header and sidebar, even with unrelated drafts. Limit writes to that skill and the affected apps. Leave all other drafts, instruction files and shared content untouched.

### Saved prompts

- Put **Prompts** beside Instructions and Skills. Start with an empty library, **New prompt** and an optional YouTube Shorts example. Save the example only on request.
- Show a title and one line of text per entry. Search the whole prompt. Pin favorites first and sort each group by title. Keep prompts out of agent and computer filters. In **Search SOPs**, show the title of a matching prompt and open its reader.
- Show the saved text as selectable plain text. **Copy prompt** excludes the title. **Add details for this use** appends a blank line and the temporary text to either action. Clear it when switching prompts. Keep it out of storage and recovery.
- Offer **Open in** only for recognized desktop handlers. Open a new draft in the selected app. Never submit, execute a command, infer a project or send the text to a website. Offer copying for unsupported or oversized drafts. Never truncate.
- Open a separate editor for New, Edit and Duplicate. Restore unfinished work when Prompts reopens. Confirm discarding changes. Move to Trash reversibly and confirm permanent deletion there.
- Keep prompts local to the active setup. Exclude them from instructions, skills, agent discovery, Apply, History, nearby sharing and Private sync.

### Configure agents

- Let people choose a detected app or **Add another app**. For an unrecognized app, let them select a supported instruction file with the system picker, preview how it will be used and undo the connection. Support exporting or copying text when the app has no compatible file or integration. Never promise that an arbitrary app reads the result.
- Add, edit or retire an agent definition with output path, optional skills directory and directory creation policy. Detect path collisions, unsafe symlinks and invalid TOML. Removing a definition leaves live files intact unless a separate cleanup is confirmed.
- Compare managed settings with observed values. Show whether memory is controlled by a native flag, instructions alone or an unverified integration. A choice that sync would overwrite must be edited at its policy source. Never present a temporary local override as durable.
- Keep personal assistants outside bulk coding-memory operations. Do not index memory content. Provide the local archive location and explain that disabling auto memory leaves conversation history intact.

### Check computers and recover

- List computers by name with their latest known status. On opening a computer, show expected revision, last observed revision, last successful check, transport, installation state and current evidence. A missing report means unknown. An older observation is dated and never presented as a live check.
- Offer local diagnostics and opt-in status refresh. Nearby pairing never authorizes remote writes. An independently configured remote management connection requires a named target, a reviewed revision, fresh status and separate approval for a remote apply. If a laptop is unreachable, record it as pending and let the other hosts finish. Do not queue an unbounded retry.
- Compare two timestamped, redacted snapshots by agent and key. Show omitted values as redacted, never equal by assumption. Keep snapshots local unless specifically reviewed for publication. Do not display plaintext credentials, command environments or unfiltered stderr.
- Show encryption enrollment and missing prerequisites. Delegate sensitive edits to the existing secure workflow. A clean template export goes to a new directory and must pass the publication check. Export never publishes a repository.

## Delivery order

1. **Install, write and share.** Package the desktop app for all three platforms. Start locally, write shared instructions, preview, apply, recover and add a second computer. Build the shared Rust operations and optional CLI alongside this flow.
2. **Skills.** Find, edit, create and import skills. Review linked destinations, conflicting copies and removals before applying changes.
3. **Specific agents and computers.** Add targeted editing, advanced connections, remote checks, comparisons, memory inspection and migration.
4. **Saved prompts.** Find, copy and reuse occasional prompts on demand.

## Engineering requirements

Use [Tauri 2 and one shared Rust engine](platform.md) for the desktop app and the optional `sopsctl` command. Keep the download small and measure memory across the whole app, including the webview.

Follow the [project instructions](../../AGENTS.md). Write self-documenting code without comments. Keep automated tests fast, deterministic and focused on distinct risks. Consolidate duplicates as the suite grows.

## Release checks

Run these scenarios manually before release. Keep automated coverage focused on distinct, fast checks. Use disposable profiles, fictional data and a disposable private workspace. Never exercise recovery on a real profile.

### Setup and accessibility

- Install, update and uninstall on each supported platform without a developer toolchain. With no account, Git, CLI, agent or network, open the editor, save, reopen and recover a draft. Preserve personal files on uninstall.
- Pair two different operating systems. Check a bad, expired and reused code, denial, connection loss and a retry. Confirm a single registration, then revoke access and verify that no further update arrives.
- Pair with existing instructions on the new computer. Confirm the conflicting file stays untouched. Inspect what was actually transferred and verify that unapproved material never left the first computer.
- Complete setup with the keyboard and a screen reader. Enlarge text to 200%, paste a code, recover from expiry and confirm the final review remains understandable without color.
- Compare desktop and CLI previews for the same draft and target. Change one source externally and verify both clients detect the stale preview. Record the [resource measurements](platform.md#resource-checks).

### Editing, sharing and recovery

1. Create a machine-specific Codex rule. Exactly one supported render changes. Move it to shared and verify the additional recipients before publishing.
2. Modify a generated file externally. Rescue only one paragraph, verify the original is recoverable and ensure no generated header enters source.
3. Edit a source externally while a draft is open. Close and reopen the app. Both edits remain available.
4. Add an unrelated file and verify that it stays out of the shared version. Change a reviewed file, the active membership or the latest version and verify that publication stops.
5. Publish while a laptop is offline. Reconnect, compare an overlapping draft, cancel, then accept a reviewed version. Restore a previous version and verify that history grows by one.
6. Import a locally shadowed skill. Cancel replacement and verify the local directory survives. Then complete the import, edit and remove it with an intact backup.
7. Compare two hosts with different memory capabilities. A coding policy change never touches a personal assistant’s profile or memory files.
8. Seed a fake credential in a settings fixture. Confirm it never enters search, logs, receipts, clipboard exports or screenshots.
9. Open an existing folder with an unknown computer. Work offline without losing drafts or writing registration files.
10. Complete the edit, review and publish flow using only the keyboard. Check a small laptop window, larger text and status indicators without color.
11. Start typing in the shared document without first choosing a file or agent. Preview Codex on two machines, then return to the draft. The destination, cursor location and text must be unchanged.
12. Start a rule that conflicts with the existing browser preference. Confirm that both rules and their overlapping scope are visible before any replacement. Back out without altering the original.
13. Open a long file with headings, comments, nested lists and code fences. Edit one sentence. Verify that all other bytes survive unchanged and that the combined preview matches the renderer for the proposed sources.
14. Draft a Codex-on-Mac addition. Confirm it appears exactly once in that preview, never in the shared document or another target. Open **Who gets this?** again and check that the squares match the example. Check that empty rows stay editable and that the preview button follows the number of sections with text. Use a fixture with a policy-only target and confirm that the sidebar explains the exception and the preview contains only the policy.
15. Switch to Skills with an unsaved shared edit. Change one skill and return. The shared draft retains its position and content, and the skill text never enters any generated instruction document.
16. Exercise a single-use invitation, expiry, cancellation, disconnect and an owner recovery file. Confirm the last owner is protected. Ensure revoked computers cannot download or publish.
17. Check the server for plaintext fixture content and labels. Confirm that anonymous reads fail, competing writers cannot replace history and published versions survive a restart. Test deployment recovery separately from local file recovery.
18. Open a skill with two existing folder links. Verify the count, apply an edit with all apps skipped and confirm the links still point to the updated source. Add a managed copy for a third agent and verify the count changes after applying.
19. Save a prompt while an instruction draft is pending. Find a phrase past the first line and add temporary details. Confirm Copy and the selected app draft preserve punctuation and line breaks. Check the no-handler and clipboard-denied paths. Quit mid-edit, resume, restore from Trash and confirm that the setup folder, agent files and sync selections remain unchanged.
20. In a disposable setup, import a public GitHub skill with scripts and media. Reopen the draft, add a managed copy, apply and compare the bytes in both folders. Restore the installation from History. Repeat with the CLI while an unrelated draft is open and confirm the draft is unchanged. Check ambiguous repositories, offline errors and a changed download between review and confirmation.
21. In a disposable setup, select four agents during skill review and verify the assigned files and agent count. Keep a different skill draft open. Disable and enable the saved skill with a shared link and managed copy. Check its files after restart and restore. Verify the other draft survives and that nested metadata stays intact when editing the description.

### Automatic Private sync

- Join a workspace and upgrade an already enrolled preview profile. Confirm automatic sync defaults to on and neither action publishes a version or applies a file. Review the first publication's enabled and verified managed apps. On a recipient, review once with an app selected and once in a separate profile with no apps selected.
- Confirm edits to two already shared files with **Apply and sync** and **Save and sync** while offline. Reopen the desktop and verify it retries from disk when the connection returns. Check launch, after-save, periodic and **Sync now** checks. Confirm clean incoming sources and approved outputs apply with History records, including source-only receive on the profile with no apps selected.
- Try a private draft, an arbitrary external edit, a host file, a new path, a local restore and a newly linked app. Confirm none is picked up automatically for publication. Change a queued file externally and verify the unapproved bytes never upload.
- Check that file additions and removals, local source or output drift, an overlapping draft, a changed app destination and competing saves all stop for review. Verify that local edits survive and that the user can review the incoming version or explicitly publish their local version.
- Turn automatic sync off with an offline upload queued. Reconnect and verify the version stays unchanged, the local edit remains and manual publish and receive still work. Publish a cloud restore and confirm it adds a version, asks for review on the publishing computer and can apply automatically on a clean recipient.
