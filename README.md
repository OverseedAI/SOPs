# SOPs

**Standard Operating Prompts** is a desktop editor for the instructions and skills you share across coding agents and computers.

Write “Run tests before pushing” once. Give Codex a browser preference that applies only on your laptop. Preview the exact text Codex will receive, with a link back to the file behind each paragraph.

**In design.** This repository contains the proposal and screen designs. There’s no desktop build to install yet.

[Read the feature spec](docs/specs/desktop.md) · [Walk through the four screens](docs/design/README.md) · [Review the release checks](docs/specs/desktop.md#release-checks)

[![SOPs design showing the shared Markdown editor alongside the files that contribute to Codex on this Mac](docs/design/instructions.jpg)](docs/design/README.md)

## What goes where?

- **Instructions** opens your full shared Markdown file. Keep headings, notes, lists and code together.
- **Skills** holds reusable workflows, like how to review a pull request. Each skill has its own folder.
- **Agent and computer settings** let you add instructions for one agent, one computer or a specific combination.

Only the generated copy combines the instructions. Selecting a different preview leaves the file you’re editing alone. Saving keeps a private draft until you decide to apply or publish it.

## How it fits

SOPs is designed to work with [Overseed AI’s agents-config CLI](https://github.com/OverseedAI/agents-config). Your personal configuration belongs in a separate private repository. This public project contains only example content.

This project is independent of [SOPS](https://getsops.io/), the secrets management tool.

## Feedback

[Open an issue](https://github.com/OverseedAI/SOPs/issues/new) with a task you want to do, the screen you’d start from and what you’d expect to happen. Please use fictional examples. Keep real instructions, credentials, machine names and logs private.

## License

SOPs is licensed under the [MIT License](LICENSE).
