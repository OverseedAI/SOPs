# A tour of SOPs

[Project overview](../../README.md) · [Setup and pairing](setup.md) · [Feature spec](../specs/desktop.md) · [Instructions](#instructions) · [Skills](#skills) · [One agent on one computer](#one-agent-on-one-computer) · [Combined preview](#combined-preview)

The editor designs come from Paraframe. The Private sync screens show the desktop preview with fictional data. Select an image to see it at full size.

## Instructions

Start typing in the shared file. In this example, “Run tests before pushing” is still a private edit. The line below the title shows who gets this document. The panel on the right shows how Codex on this Mac will use it.

[![Shared instructions with a draft in the Testing section and a list of the source files used for Codex](instructions.jpg)](instructions.jpg)

Hover over a green line beside the text to compare the original with your draft. Click to keep the comparison open. With the keyboard, use Tab to reach a change, Down Arrow to read longer changes and Escape to close. The same controls work in Skills.

### App updates

Use **Manage → Check for app updates** for the version, release channel and download preference. Once an update is ready, a small action beside **Manage** opens the release notes. **Later** leaves the editor open. **Restart to update** saves private edits before relaunch. A download or verification failure stays in this panel.

## Skills

A pull request review is a repeatable task. Put the steps in a skill and choose which agents can use it. Its full text stays out of the shared instructions.

[![Skills library with Pull request review selected, showing when to use it and the review steps](skills.jpg)](skills.jpg)

## One agent on one computer

Choose **Added for Codex on this Mac** in the preview panel to open a separate file. The title, path and audience all change. The browser preference belongs here. The shared draft stays where you left it.

[![Codex on this Mac editing hosts/laptop/codex.md with three browser instructions and a link back to the shared file](mac-addition.jpg)](mac-addition.jpg)

## Combined preview

Choose **Preview the full result**. The shared testing note and the Mac browser preference now appear in one read-only document. Each **Edit source** link opens the file that owns that text. The memory policy in this example is optional and depends on the connected configuration.

[![Read-only Codex preview showing the shared draft, managed policy, agent, computer and agent-on-computer additions in order](preview.jpg)](preview.jpg)

[Review what happens when you publish](../specs/desktop.md#review-and-distribute)

## Review changes

If the Codex file needs a decision, choose **Skip Codex this time** or uncheck Codex to keep its current file for this save. With multiple apps selected, **Skip all apps** clears the selection. Choose **Save setup files** when no apps are selected.

Use the footer link to jump to the first issue or file that needs a decision. Open **Compare changes** to see the edits. Expand any folded lines to read the surrounding text. To replace the Codex file, check **Back up and replace the Codex instructions** before choosing **Apply locally**. SOPs saves the original in History first.

## Private sync

Open **Manage → Private sync**. The top line tells you which version is available. The line below tells you which version last matched this computer. A sole owner can save a recovery file here.

[![Private sync on a local test workspace with version history, computer access, invitations and owner recovery](private-sync.png)](private-sync.png)

If another computer published first, review its changes before replacing them. The review below warns that the next version would leave out a previously shared addition. The older copy remains available in history.

[![Reviewing a new publication with an explicit acknowledgement for an unapplied version](review-version.png)](review-version.png)

On another computer, compare the incoming version with any private edits. If the local draft overlaps, the app keeps it and asks before replacing a saved source.

[![Reviewing a shared update next to a preserved local draft before accepting it](review-update.png)](review-update.png)

[Connect or recover a computer](../preview.md#private-sync)

## Logo

The [Equal Words logo](../brand/sops-logo.svg) pairs two lines of text with a speech bubble. The lines form an equals sign for the instructions shared across agents.

Use the [green mark](../brand/sops.svg) (`#075534`) at 22 px in the toolbar and 48 px on the welcome screen. The [SOPs lettering](../../src/wordmark.svg) is outlined Figtree Bold. A [transparent PNG](../brand/sops.png) is available for raster use.

The [desktop icon](../brand/icon.svg) places the white mark on green. Use the [16 px drawing](../brand/icon-16.svg) for the smallest size to keep both lines clear.
