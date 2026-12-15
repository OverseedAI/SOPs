# <img src="docs/brand/sops.svg" width="48" height="48" align="center" alt=""> SOPs

**Standard Operating Prompts** is a desktop editor for the instructions and skills you share across AI agents on macOS, Windows and Linux.

Write “Run tests before pushing” once. Give Codex a browser preference that applies only on your laptop. Preview the exact text Codex will receive, with a link back to the file behind each paragraph.

**In design.** This repository contains the proposal and screen designs. There’s no desktop build to install yet.

[See setup and pairing](docs/design/setup.md) · [Tour the editor](docs/design/README.md) · [Read the feature spec](docs/specs/desktop.md)

[![SOPs design showing the shared Markdown editor alongside the files that contribute to Codex on this Mac](docs/design/instructions.jpg)](docs/design/README.md)

## Start on one computer

Open SOPs and start writing. The editor works offline without an account, a terminal or any developer tools. Choose which apps receive your instructions and review the changes before applying them.

To add another computer, open **Manage → Computers → Add a computer**. Enter the one-time code in SOPs on the other computer, approve what to share and review the files there. Both computers need to be on the same network for nearby sharing.

## What goes where?

- **Instructions** opens your full shared Markdown file. Keep headings, notes, lists and code together.
- **Skills** holds reusable workflows, like how to review a pull request. Each skill has its own folder.
- **Agent and computer settings** let you add instructions for one agent, one computer or a specific combination.

Only the generated copy combines the instructions. Selecting a different preview leaves the file you’re editing alone. Saving keeps a private draft until you decide to apply or publish it.

## How it fits

The plan pairs a lightweight Tauri 2 desktop app with a shared Rust engine. An [optional command line](docs/specs/platform.md#optional-cli) will expose the same operations as `sopsctl`. The name leaves `sops` available for the independent [SOPS secrets tool](https://getsops.io/).

Existing [agents-config](https://github.com/OverseedAI/agents-config) folders and private Git sync are optional. Keep personal configuration out of this public project.

[Platform decisions](docs/specs/platform.md) · [Engineering rules](AGENTS.md) · [Release checks](docs/specs/desktop.md#release-checks)

## Feedback

[Open an issue](https://github.com/OverseedAI/SOPs/issues/new) with a task you want to do, the screen you’d start from and what you’d expect to happen. Please use fictional examples. Keep real instructions, credentials, machine names and logs private.

## License

SOPs is licensed under the [MIT License](LICENSE).
