# A tour of SOPs

[Project overview](../../README.md) · [Setup and pairing](setup.md) · [Feature spec](../specs/desktop.md) · [Instructions](#instructions) · [Skills](#skills) · [One agent on one computer](#one-agent-on-one-computer) · [Combined preview](#combined-preview)

The Instructions and Skills screenshots show the desktop preview with fictional data. Select an image to see it at full size.

## Instructions

Start typing in the shared file. In this example, “Run tests before pushing” is still a private edit. The line below the title shows who gets this document. The sidebar shows the sources for the selected app and computer. For Codex on this Mac, the four audience rows are **All apps on all computers**, **Codex on all computers**, **All apps on this Mac** and **Codex on this Mac only**.

The first time you open the sidebar, point to a row or focus it with Tab. The example shows a check beside each app that would read those instructions. Each square in the row matches one app on one computer. Choose **Who gets this?** to show or hide the example.

[![Shared instructions with a draft in the Testing section and a list of the source files used for Codex](instructions.jpg)](instructions.jpg)

Hover over a green line beside the text to compare the original with your draft. Click to keep the comparison open. With the keyboard, use Tab to reach a change, Down Arrow to read longer changes and Escape to close. The same controls work in Skills.

### App updates

Use **Manage → Check for app updates** for the version, release channel and download preference. Once an update is ready, a small action beside **Manage** opens the release notes. **Later** leaves the editor open. **Restart to update** saves private edits before relaunch. A download or verification failure stays in this panel.

## Skills

A pull request review is a repeatable task. Put the steps in a skill and choose which agents can use it. Its full text stays out of the shared instructions.

The sidebar shows one line of each description. Search includes the entire description, even the words past the ellipsis. Select a skill to read it in full. Agent-filtered search includes apps with detected links to the skill.

**Available to 4 agents** means SOPs found the skill in four app folders. Each app counts once, whether it links to the shared folder or has a verified copy. A selection in a draft only counts after the copy is in place.

[![Skills library with Pull request review selected, showing when to use it and the review steps](skills.jpg)](skills.jpg)

Choose **Available to 4 agents** to see their names. The agents under **Already linked** read the same files. Applying edits updates the skill for all of them, even when you skip their app updates. SOPs leaves these links in place. If other apps can receive a copy, choose them under **Copies managed by SOPs**.

[![Skill settings showing existing links for Antigravity, Claude Code, Codex and Pi](skill-links.jpg)](skill-links.jpg)

## One agent on one computer

Choose **Codex on this Mac only** in the sidebar to open its separate file. Empty rows are editable too. The title, path and audience all change. The browser preference belongs here. The shared draft stays where you left it.

[![Codex on this Mac editing hosts/laptop/codex.md with three browser instructions and a link back to the shared file](mac-addition.jpg)](mac-addition.jpg)

## Combined preview

Plus signs show that the app reads matching text together. Choose **Read all 4 together** when four sources have text. The count follows the number of sources with text. With fewer than two, choose **Preview instructions**.

The shared testing note and the Mac browser preference appear together in a read-only document. Choose **Edit source** to open the file that owns a passage. Switch previews as often as you like. **Back to editor** returns to the draft you left.

Some setups include a coding memory policy. When OpenCode receives just the policy, the other rows show **Except OpenCode**. Select OpenCode to see the policy on its own.

[![Read-only Codex preview showing the shared draft followed by the app, computer and combined additions](preview.jpg)](preview.jpg)

[Review what happens when you publish](../specs/desktop.md#review-and-distribute)

## Review changes

If the Codex file needs a decision, choose **Skip Codex this time** or uncheck Codex to keep its current file for this save. With multiple apps selected, **Skip all apps** clears the selection. Choose **Save setup files** when no apps are selected.

Use the footer link to jump to the first issue or file that needs a decision. Open **Compare changes** to see the edits. Expand any folded lines to read the surrounding text. To replace the Codex file, check **Back up and replace the Codex instructions** before choosing **Apply locally**. SOPs saves the original in History first.

## Private sync

Open **Manage → Private sync** to see the available version and the version that last matched this computer. **Automatic sync** is on by default after enrollment. After the first version review, use **Sync now** to check immediately. Turn **Automatic sync** off to cancel queued uploads and keep publishing and receiving by hand. A sole owner can save a recovery file here.

The screenshots in this section show an earlier preview, before the automatic sync control was added.

[![Private sync on a local test workspace with version history, computer access, invitations and owner recovery](private-sync.png)](private-sync.png)

Use **Publish first version** to establish the shared files and see which verified managed apps can receive updates on the first computer. When a save includes shared files, show their paths above the local app selection. Label the action **Apply and sync** if any apps are checked or **Save and sync** if none are checked. Once this computer is up to date, **Done** is the primary action. **Change shared files** opens a publication review. Expand the shared file count and choose **Review files and choose apps** to change which local apps receive updates. The review below warns that the next version would omit a previously shared addition. The older copy remains in history.

[![Reviewing a new publication with an explicit acknowledgement for an unapplied version](review-version.png)](review-version.png)

On another computer, open **Review update** the first time and choose the apps to update. You can save just the setup files. Later versions with the same shared files can apply automatically to clean local files and approved destinations. Changes to the file list or local files that need a decision bring you back to review. The app preserves overlapping drafts.

[![Reviewing a shared update next to a preserved local draft before accepting it](review-update.png)](review-update.png)

[Connect or recover a computer](../preview.md#private-sync)

## Logo

The [Equal Words logo](../brand/sops-logo.svg) pairs two lines of text with a speech bubble. The lines form an equals sign for the instructions shared across agents.

Use the [green mark](../brand/sops.svg) (`#075534`) at 22 px in the toolbar and 48 px on the welcome screen. The [SOPs lettering](../../src/wordmark.svg) is outlined Figtree Bold. A [transparent PNG](../brand/sops.png) is available for raster use.

The [desktop icon](../brand/icon.svg) places the white mark on green. Use the [16 px drawing](../brand/icon-16.svg) for the smallest size to keep both lines clear.
