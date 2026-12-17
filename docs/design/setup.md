# Set up SOPs

[Project overview](../../README.md) · [Everyday editing](README.md) · [Setup requirements](../specs/desktop.md#first-launch)

These Paraframe designs show the intended setup on Linux, macOS and Windows. The names and code are examples. See [what works in the preview](../preview.md).

## Start on one computer

Choose **Start on this computer** to write shared instructions right away. You can work offline. If you have a setup folder already, you can open it here.

[![Linux welcome screen with the option to start locally, join another computer or open an existing folder](welcome.jpg)](welcome.jpg)

## Add a second computer

### With a private workspace

Choose **Open a private invitation** on the welcome screen. If you already have a setup, choose **Manage → Private sync → Open invitation…**. Choose the invitation file, check the server and name this computer. Anyone with the unused file can join and read the published history.

Joining leaves your files and published history alone. Automatic sync is on by default. You can turn it off before connecting or later under **Manage → Private sync**. Choose **Review update** to check the shared files and select the local apps, if any. Later versions can apply automatically when the file list stays the same and this computer's files are clean.

An owner can generate a one-use file under **Manage → Private sync → Invite a computer**. It expires in 15 minutes. See [the screen guide](README.md#private-sync) and [owner recovery](../preview.md#restore-or-disconnect).

### On the same network

The Paraframe examples below show nearby pairing. The preview labels the choices **Add nearby computer** and **Join a nearby computer**.

In this example, Home Mac has your instructions and you want to use them on Travel PC. Install SOPs on both and open them on the same network.

#### Get a code on Home Mac

Open **Manage → Computers → Add nearby computer**. The code expires. You can cancel it or get a new one.

[![Home Mac showing a time-limited six-digit code and directions for the other computer](invite.jpg)](invite.jpg)

#### Ask to join from Travel PC

Choose **Join a nearby computer**, check the name to share, type or paste the code and select **Ask to join**. This sends a request to Home Mac.

[![Windows join screen with a single code field and the Ask to join button](join.jpg)](join.jpg)

#### Approve sharing on Home Mac

Check the name of the requesting computer. Read what it will receive and decide whether to include any skills. Approval includes future published updates to those items. Travel PC still reviews changes before applying them.

[![Home Mac asking permission to share published instructions with Travel PC, with skills left out by default](approve.jpg)](approve.jpg)

#### Choose what changes on Travel PC

Codex has no instructions yet. You can read the proposed file before creating it. Claude Code already has personal instructions, so it starts unchecked. Leave without changes or confirm **Set up Codex on this PC**.

[![Travel PC selecting Codex for setup and preserving the existing Claude Code file](apply.jpg)](apply.jpg)

Next, [edit the shared document and preview a specific agent’s instructions](README.md#instructions).
