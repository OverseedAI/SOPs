# A tour of SOPs

[Project overview](../../README.md) · [Setup and pairing](setup.md) · [Feature spec](../specs/desktop.md) · [Instructions](#instructions) · [Skills](#skills) · [Prompts](#prompts) · [One agent on one computer](#one-agent-on-one-computer) · [Combined preview](#combined-preview)

The screenshots use fictional data. Select an image to see it at full size.

## Instructions

Start typing in the shared file. In this example, “Run tests before pushing” is still a private edit. The line below the title shows who gets this document. The sidebar shows the sources for the selected app and computer. For Codex on this Mac, the four audience rows are **All apps on all computers**, **Codex on all computers**, **All apps on this Mac** and **Codex on this Mac only**.

The first time you open the sidebar, point to a row or focus it with Tab. The example shows a check beside each app that would read those instructions. Each square in the row matches one app on one computer. Choose **Who gets this?** to show or hide the example.

[![Shared instructions with a draft in the Testing section and a list of the source files used for Codex](instructions.jpg)](instructions.jpg)

Hover over a green line beside the text to compare the original with your draft. Click to keep the comparison open. With the keyboard, use Tab to reach a change, Down Arrow to read longer changes and Escape to close. The same controls work in Skills.

### App updates

Use **Manage → Check for app updates** for the version, release channel and download preference. Once an update is ready, a small action beside **Manage** opens the release notes. **Later** leaves the editor open. **Restart to update** saves private edits before relaunch. A download or verification failure stays in this panel.

## Skills

**Scene builder** is a reusable workflow for planning a camera move. Edit the skill once, then choose which apps get it. Its full text stays out of the shared instructions.

Choose **Add → Import from GitHub** and paste a public repository, folder or `SKILL.md` link. When SOPs finds several skills, a list of folders appears. Choose one and select **Import as draft**. The editor opens the imported instructions. **Choose agents** and **Review changes** open the same skill review. Pick agents individually or choose **Select all**. Confirm the file destinations before installing. **Add → New skill or local folder** also works offline.

For more than five files, one file picker and a count replace the row of file buttons. Text opens in the editor. Media opens a read-only view with the size and checksum. Review groups file changes under the skill name. Open a destination to inspect individual files.

**When to use this skill** wraps long descriptions. Editing it preserves the other metadata, including nested settings. If the description cannot be edited separately, the full file opens with its metadata in plain text.

The sidebar shows one line of each description. Search includes the entire description, even the words past the ellipsis. Select a skill to read it in full. Agent-filtered search includes apps with detected links to the skill.

The count in the Skills header shows availability on this computer, for example “4 agents on this Mac”. Each app with a matching shared link or a verified managed copy counts once. Pending changes, broken links and links to other skills are excluded.

[![A saved skill with four agents and an Enabled switch](skill-enabled.png)](skill-enabled.png)

Use the **Enabled** switch and confirm **Disable skill**. The skill stays in the library with its files and assignments. Select **Disabled** and confirm **Enable skill** to make it available again. A switch leaves pending edits in their drafts.

[![Disable Scene builder and keep its four direct links](disable-skill.png)](disable-skill.png)

Select the count to open **Where it’s available**. Select a local app to see its shared link or managed copy. You can stage adding or removing an eligible managed copy in a local draft. When the only edits to this skill are copy changes, the header and sidebar both offer **Review skill copies**. Other drafts stay out of that review. Confirm the updates to the listed agents. SOPs keeps external links intact. Saving edits to a shared skill updates the files those links point to.

Open **Manage files** to rename the skill, add or remove a file, or see file locations. Skill contents stay together in their own folder.

[![Four apps on this Mac and one on Office have Scene builder. Selecting Codex on Office offers to request a copy.](skill-links.jpg)](skill-links.jpg)

Turn on [Share skill availability](../preview.md#skill-availability) on each computer you want to see. Select a computer below the second screen. Checks show verified links and copies, a plus offers a copy, and a clock marks a pending change. Missing reports show **Unknown**. Older reports show **Last known**.

You can request that another computer add or remove a managed copy. Review is required on that computer before any app files can change. The request carries no skill files, leaves workspace access intact and makes no file changes on its own.

[![Office can decline Cedar’s request or add it to a draft for local review](skill-request.jpg)](skill-request.jpg)

## Prompts

Keep the prompts you reach for occasionally here. The same compact list as Skills shows a title and one line of text. A pin keeps a favorite at the top. Search works across the entire prompt.

[![A saved video editing prompt with Copy prompt, Open in and Add details for this use](prompts.jpg)](prompts.jpg)

Select a prompt to read it. **Add details for this use** lets you include today’s transcript while keeping the saved version reusable. **Copy prompt** copies the text without the title. **Open in** offers supported apps on this computer and prepares a draft for you to send.

Use **Edit** to change the saved prompt. The **…** menu holds Pin, Duplicate and Move to Trash. See [where prompts are stored](../preview.md#saved-prompts).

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

A skill appears once, with a row for the shared library and each app copy that will change. The counts separate new, updated and removed files. When importing just to the library, **Save to library** makes the destination clear. Use the checkboxes in **Review skill** to assign the skill to local agents. Confirm **Add to 4 agents** to save all four copies in this example.

[![Four agent copies and their file counts](review-agents.png)](review-agents.png)

[![A new skill with 257 files and no app copies](review-skill.png)](review-skill.png)

Choose **View files** to see a folder’s contents. Find a file by name or path, then use the arrow keys in the list to compare one file at a time. The list moves above the comparison on narrow screens. **Hide files** returns to the summary.

[![The file picker and SKILL.md preview for Scene builder](review-files.png)](review-files.png)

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
