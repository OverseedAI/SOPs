# SOPs desktop feature spec

**Status** — Design proposal for review. The screens use fictional examples. This document describes the intended behavior of the desktop app.

[Project overview](../../README.md) · [Screen designs](../design/README.md) · [Delivery order](#delivery-order) · [Release checks](#release-checks)

## What people open the app to do

1. **[Edit shared instructions](../design/README.md#instructions).** Open the full `shared/core.md` document after setup, the same file as `agents edit`. Start typing without first choosing an agent. Show the file’s audience even when the preview is closed.
2. **[Manage skills](../design/README.md#skills).** Keep a searchable library one click away. Edit each skill’s purpose, `SKILL.md` and supporting files together. Linking a skill makes it available without inserting its text into the shared file.
3. **[Customize one agent or computer](../design/README.md#one-agent-on-one-computer).** Open an addition in the same editor. The title, path and audience change together. Return to the shared draft in one click. Keep connections, machine status, memory and history under **Manage**.

## Where a rule lives

A rule is a sentence, list item or section in one Markdown file. Preserve headings, paragraphs, blank lines, comments, links, code blocks and ordering. There is no separate rule database.

**Only the generated copy combines the files.** An addition never changes the shared document. The [public CLI renderer](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L245-L256) reads the four sources below in order. It skips missing or empty optional files.

| Example | Source in the configuration repository | Who receives it |
| --- | --- | --- |
| Run tests before pushing. | `shared/core.md` | Every agent using the shared file |
| Stay inside the workspace. | `agents/codex/extra.md` | Codex on each computer |
| Use the selected Xcode. | `hosts/laptop/host.md` | Agents using this laptop’s instructions |
| Check web pages in Chrome. | `hosts/laptop/codex.md` | Codex on this laptop only |

[Preview Codex on this Mac](../design/README.md#combined-preview). It receives all four passages. Claude Code on the laptop receives the first and third. Codex on another computer receives the first two, plus any additions for that computer.

The connected configuration determines the final result. The mockups illustrate a configuration that adds a managed coding memory policy after the shared document and sends only that policy to OpenCode. The public CLI revision linked above has no such policy layer. Show exceptions next to the title when applicable. Calculate recipients by comparing generated output before and after an edit. Distinguish skipped targets from unknown installations.

**Selecting a preview changes what you inspect. Opening a source changes what you edit.** The read-only preview includes private edits and identifies each passage’s source. Conflicts remain visible. A later passage does not automatically override an earlier one.

## Everyday behavior

- Open the shared file after setup. Restore selection, scroll and unsaved text when switching between documents. Jump to a heading or search the current document. Search across files on request. A result opens the matching text in its source.
- Keep quick capture as a shortcut. A shared note goes into **Quick notes** in `shared/core.md`, like `agents add`. A targeted note belongs only in its chosen file. Show the destination and affected audience before saving. Store each note once.
- A new addition starts empty with the intended audience visible. Never prefill it with inherited instructions. A scope change moves the original text in one reviewed patch. Do not silently widen its reach.
- Preserve private drafts across app restarts. Save keeps the draft local. **Review and publish** opens a comparison of every source that would publish together. Confirmation is required before applying or publishing. Saving in SOPs must never invoke a CLI command that publishes changes.
- Preview reports expected content. Machine status reports what was last verified. A publication confirmation distinguishes the two. Supply technical detail on demand, and surface a blocker only where the user can fix it.
- Use ⌘F to find, ⌘K to search across sources and ⌘S to save a private draft. Use Ctrl on other platforms. Support keyboard navigation, visible focus and text labels for status. Escape dismisses a menu first. Enter in Markdown adds a new line.
- On narrow windows allow the preview to close without losing its selection. Keep **Show preview** and the audience beside the title. Wrap long paths. The text editor must remain usable at larger font sizes.

## A review from start to finish

1. Add “Run tests before pushing” to **Testing** in the shared file. Save the draft. No checkout or generated file changes.
2. Choose **Codex** and **This Mac** in the preview. Open the browser addition and return. The shared draft and cursor survive.
3. Choose **Preview the full result**. Confirm the testing rule appears once. Switch to a different computer and confirm the laptop’s browser rule disappears.
4. Choose **Review and publish**. Inspect the source diff, affected outputs and any blocked actions. Closing the review preserves the draft.
5. Confirm **Publish change**. Show which local steps succeeded and the revision that reached the remote repository. Each other computer stays pending until it reports matching output.

## Status details

Machine details show what is verified. A preview shows what would change. From a machine, inspect the combined rules for an agent even when the pair has no dedicated source file.

| Evidence | What the user can do |
| --- | --- |
| External edit detected | Select individual additions. Start with only the affected agent on that machine. Allow separate destinations and preview any wider reach. |
| Draft saved | Inspect the source patch, continue editing or discard the draft without touching live files. |
| Applied here | Inspect local output. Indicate whether it differs from the published revision. |
| Published, awaiting check-in | Show the revision and each host’s next known update method. Offer an explicit refresh. |
| Verified | Show when the machine last reported that revision and matching outputs. |
| Unknown or unreachable | Show the last observation and when it was made. Preserve it separately from the current state. |

Review stays available when a blocking item prevents publication. Each blocker opens the exact unresolved change. Restoring a generated file saves a recoverable copy first and offers Undo. Selecting a wider scope always requires a deliberate choice.

## Release requirements

### Connect a repository

- Offer the discovered checkout, choose another existing checkout, or initialize from a clean template in an empty destination. Never execute a newly selected repository’s scripts before the user trusts it.
- Detect a missing CLI, unknown hostname, template placeholder, incompatible version, absent Git credentials and missing upstream separately. Provide the specific fix and a retry. Allow safe inspection without Git connectivity.
- Map this machine to one host entry. Preview the hostname and aliases. Prevent duplicate aliases. Offer hourly updates only when the tool supports them. Show the actual scheduler state on return. A remote computer receives published changes through its configured update schedule, a manual update or a separately approved remote apply.
- When an older registry is detected, offer a read-only inventory and a proposed import. Compare same-name skills and preserve every original until the replacement is verified.

### Find and edit instructions

- Search text across allowed source layers and skills. Filter by agent, host and scope. Show matching rules with their scope. Reveal source lines and inheritance on request. Exclude secrets, private archives, conversation logs, Git internals and generated output from indexing.
- Quick capture identifies its source and shows the affected targets before saving. Make the exact path available on review under More options. Support creating, editing, moving and removing a rule, including undo of an unsaved move. A move must remove the old occurrence in the same patch.
- Offer rendered preview for any supported combination. Let a click on a paragraph open its source line. Use the real renderer and a verified source map. Label offline predictions as previews. Disable publication when the preview cannot be reproduced.
- Surface exact duplicates separately from potential contradictions. Flag competing rules for review with both excerpts and overlapping scopes. The user decides whether to keep, narrow or remove them. Never silently rewrite instructions. No remote model is required.
- Keep private drafts outside the checkout until review. Support keyboard search, save, undo, navigation and recovery after closing. Show unsaved, saved locally and published states in words.

### Review and distribute

- **Apply locally** under More options writes the reviewed sources and regenerates local files without pushing. Remember which files changed so they can be reviewed for publication later.
- **Update from remote** in Machines pulls and reapplies published changes. Preserve private drafts. If local changes overlap incoming edits, open a comparison before writing.
- **Publish change** first checks for upstream changes, then applies, commits and pushes the reviewed patch. If a pull changes the preview, return to review. Show the complete patch and any effects on skills, settings or installers before confirmation.
- Recheck the base commit, local hashes and upstream before writing. Block publication if any unreviewed tracked, staged or untracked files are present. Never imply a per-file publish by invoking whole-repo sync.
- Preserve a manual edit to generated output before repair. Compare the last known render, the live file and the proposed render. Let users copy individual changes to source or restore from source after review. If the base is unknown, say so and offer a two-way diff.
- Show one current action and let the user expand its steps. If push fails after a commit, report that local changes are safe and offer to retry the push without duplicating the commit. If an external edit or pull conflicts with a draft, keep both and offer a three-way comparison with their common base. Refresh clean files automatically. A successful push alone cannot mark remote machines current.
- Keep local operation receipts with revision, changed paths, stage results and timestamps. Revert a published change through a reviewed inverse patch. Never reset shared history.

### Manage skills

- Inventory shared, host-specific, built-in, local-only, missing, broken and shadowed skills. Show where each resolves on disk. Search names and descriptions. Open the instructions and inspect bundled scripts without running them.
- Create or import a skill, edit its instructions and assets, rename it, or remove it with an affected-link preview. Preserve a same-name local directory and offer a comparison before replacement. Delete only managed links. Distinguish removing a shared skill everywhere from undoing a draft.

### Configure agents

- Add, edit or retire an agent definition with output path, optional skills directory and directory creation policy. Detect path collisions, unsafe symlinks and invalid TOML. Removing a definition leaves live files intact unless a separate cleanup is confirmed.
- Compare managed settings with observed values. Show whether memory is controlled by a native flag, instructions alone or an unverified integration. A choice that sync would overwrite must be edited at its policy source. Never present a temporary local override as durable.
- Keep personal assistants outside bulk coding-memory operations. Do not index memory content. Provide the local archive location and explain that disabling auto memory leaves conversation history intact.

### Check machines and recover

- List machines by name with their latest known status. On opening a machine, show expected revision, last observed revision, last successful check, transport, installation state and current evidence. A missing report means unknown. An older observation is dated and never presented as a live check.
- Provide local diagnostics and opt-in remote refresh through configured host aliases. Read-only by default. A remote apply requires a named target, reviewed revision and fresh status. If a laptop is unreachable, record it as pending and let the other hosts finish. Do not queue an unbounded retry.
- Compare two timestamped, redacted snapshots by agent and key. Show omitted values as redacted, never equal by assumption. Keep snapshots local unless specifically reviewed for publication. Do not display plaintext credentials, command environments or unfiltered stderr.
- Show encryption enrollment and missing prerequisites. Delegate sensitive edits to the existing secure workflow. A clean template export goes to a new directory and must pass the publication check. Export never publishes a repository.

## Delivery order

1. **Shared writing and preview.** Connect an existing checkout, edit the whole document, find text, jump to headings, see the combined copy, review a draft and publish safely. Include local recovery from the first build.
2. **Skills.** Find, edit, create and import skills. Review linked destinations, conflicting copies and removals before applying changes.
3. **Specific agents and machines.** Add targeted editing, connection management, remote checks, comparisons, memory inspection, migration and advanced maintenance. Keep the CLI available for operations the installed version cannot safely stage.

## Implementation boundaries

Prefer a local Tauri shell, a React editor and a trusted CLI reached through typed commands. No account or listening port is required. Keep credentials out of the webview. Treat the configuration repository as user data. Discover its location with `agents repo`, confirm the path, remote and host, and read the target definitions in `agents.toml`.

The [public CLI](https://github.com/OverseedAI/agents-config) is a starting point. Some versions [sync on editor exit](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L734-L761) and [stage the entire checkout](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L798-L823). Even a preview can [prompt to register an unknown host](https://github.com/OverseedAI/agents-config/blob/9789aed85724205b6cd2941d63763d2c75bfbbb6/apply.sh#L163-L180). Probe supported operations, use a noninteractive process with an explicit host and keep unsupported actions unavailable. The preview must never register a machine or run an installer.

| Required capability | Existing starting point | Work still needed |
| --- | --- | --- |
| Inspect | repo, status, doctor, auto status | Return typed results and observation times. Separate network refresh from local inspection. |
| Explain a render | `render`, `apply --dry-run` | Include line origins, policy layers, proposed effects and host-specific skips. Share planning logic with execution. |
| Stage edits | `add`, `edit`, `skill add`, `skill rm` | Keep drafts local and check for external changes. Never invoke an immediate publish command on Save. |
| Publish safely | apply, update, sync | Validate the reviewed path set and base revision under a lock. Return stage receipts and preserve recoverable failures. |
| Verify remote state | snapshot, compare | Add read-only host reports and revision-specific verification. A redacted settings snapshot cannot prove deployment. |

## Release checks

Run against disposable homes and a temporary Git remote. Use example data in prototypes. Never test a destructive action on a live profile.

1. Create a machine-specific Codex rule. Exactly one supported render changes. Move it to shared and verify the additional recipients before publishing.
2. Modify a generated file externally. Rescue only one paragraph, verify the original is recoverable and ensure no generated header enters source.
3. Edit a source externally while a draft is open. Close and reopen the app. Both edits remain available.
4. Add an unrelated file between preview and publish. Publication stops and no unrelated content enters Git.
5. Simulate an offline laptop and a failed push. A retry produces one commit. The laptop remains pending until verified.
6. Import a locally shadowed skill. Cancel replacement and verify the local directory survives. Then complete the import, edit and remove it with an intact backup.
7. Compare two hosts with different memory capabilities. A coding policy change never touches a personal assistant’s profile or memory files.
8. Seed a fake credential in a settings fixture. Confirm it never enters search, logs, receipts, clipboard exports or screenshots.
9. Launch with no CLI, no network and an unknown host. The app explains each condition and supports recovery without losing drafts.
10. Complete the edit, review and publish flow using only the keyboard. Check a small laptop window, larger text and status indicators without color.
11. Start typing in the shared document without first choosing a file or agent. Preview Codex on two machines, then return to the draft. The destination, cursor location and text must be unchanged.
12. Start a rule that conflicts with the existing browser preference. Confirm that both rules and their overlapping scope are visible before any replacement. Back out without altering the original.
13. Open a long file with headings, comments, nested lists and code fences. Edit one sentence. Verify that all other bytes survive unchanged and that the combined preview matches the renderer for the proposed sources.
14. Draft a Codex-on-Mac addition. Confirm it appears exactly once in that preview, never in the shared document or another target. Use a fixture with a policy-only target and show that it skips the shared text.
15. Switch to Skills with an unsaved shared edit. Change one skill and return. The shared draft retains its position and content, and the skill text never enters any generated instruction document.
