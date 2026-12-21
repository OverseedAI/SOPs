# <img src="docs/brand/sops-logo.svg" width="169" height="48" alt="SOPs">

**Standard Operating Prompts** is a desktop app for managing agent instructions, shared skills and personal prompts on macOS, Windows and Linux.

Write “Run tests before pushing” once. Give Codex a browser preference that applies only on your laptop. Preview the exact text Codex would receive and open the source of any passage.

**Developer preview** · [Private sync](docs/preview.md#private-sync) · [Try an example](docs/preview.md#try-the-example) · [Update SOPs](docs/preview.md#update-sops) · [Build locally](#build-locally) · [Read the verification notes](docs/preview.md#verification)

The desktop app and optional CLI are available in source. Signed installers will appear on [GitHub Releases](https://github.com/OverseedAI/SOPs/releases) after publisher verification.

[![SOPs showing which instructions Codex reads on this Mac](docs/design/instructions.jpg)](docs/design/README.md)

## Start on one computer

1. Choose **Start on this computer** and write your shared instructions. You can work offline without an account.
2. Choose **Manage → Connected apps** when you’re ready to connect an app. The file path shows where its instructions will go.
3. Pick an app and computer in the sidebar. Choose **Preview instructions** to see what the app would read. When several files have text, the button shows how many you can read together.
4. Open **Review changes** and check the file differences. Uncheck any app you want to skip this time. Choose **Apply locally** to update the selected apps or **Save setup files** with every app unchecked. Recovery copies are in **Manage → History and recovery**.

Edits start as private drafts. Your setup stays local until you enroll in Private sync or choose to share with a nearby computer.

Already use `agents-config`? [Open your existing folder](docs/preview.md#use-an-existing-agents-config-folder) and choose **Save setup files** to keep using `agents sync` for distribution. If the setup uses Private sync too, turn off **Automatic sync** to keep these saves out of automatic publication.

## What goes where?

| To change | Open |
| --- | --- |
| Instructions everyone should follow | **Instructions** opens the complete shared Markdown document. |
| One app or one computer | Choose a row such as **Codex on this Mac only**. Empty rows open a new draft. |
| A skill from GitHub | Open [**Skills → Add → Import from GitHub**](docs/preview.md#skills) or [ask an agent to install it](docs/preview.md#install-a-skill-with-an-agent). |
| A reusable workflow | In **Skills**, select the agent count to see which apps use a skill on this computer and [compare another computer](docs/preview.md#skill-availability). |
| A request you use occasionally | Save it in [**Prompts**](docs/preview.md#saved-prompts). Copy it or open a draft when you need it. It stays out of your agents’ skills and instructions. |
| Computers on different networks | **Manage → Private sync** lets invited computers publish, compare and restore shared versions. |
| Nearby computers | **Manage → Computers** lets you pair directly and choose what each computer receives. |

Choose **Who gets this?** and point to a row to see which apps and computers it covers. The app reads the matching instructions together. Each file stays separate, and switching the preview keeps your edits where you wrote them.

[Walk through setup](docs/design/setup.md) · [Tour the editor](docs/design/README.md) · [Understand drafts, sharing and recovery](docs/preview.md)

## Private sync

Use **Manage → Private sync → Open invitation…** with an owner file or an invitation from a workspace owner. A new computer can choose **Open a private invitation** at launch. An invitation grants access to all published history. Keep it private.

Automatic sync is on by default for each enrolled computer. Start with **Publish first version** or **Review update** to confirm the shared files and see which local apps can receive updates. After that, **Review changes** lists the files that will sync. Choose **Apply and sync** to update selected apps too, or **Save and sync** to save only the setup files here. Other computers apply updates while SOPs is open if the shared file list matches and no local edits conflict. Private drafts stay on this computer. Changes that need a decision wait for review.

SOPs encrypts each version on your computer before sending it to the [version service](cloud/README.md). Restoring an older version adds a new entry to history. Turn **Automatic sync** off in **Manage → Private sync** to publish and receive manually.

**Share skill availability** is optional on each computer. After sharing a skill, turn it on to show other workspace members which apps have that skill. Another computer can request a copy. You decide whether to install it here.

This is an invite-only pilot. There is no public signup. You can keep working locally, share directly on your network, or [run your own server](cloud/README.md#local-walkthrough).

## Build locally

Install Rust, Node.js, pnpm 10.33.0 and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your operating system. The editor uses React and TypeScript. Both clients use the same Rust engine.

```sh
pnpm install --frozen-lockfile
pnpm check
pnpm test
```

Run the desktop app with an isolated profile for development. Use a new folder and fictional instructions.

```sh
SOPS_PROFILE="$(mktemp -d)" pnpm dev
```

In PowerShell, set `$env:SOPS_PROFILE` to a new absolute directory before running `pnpm dev`. The [build guide](docs/preview.md#build-the-packages) covers platform installers, Docker and the optional `sopsctl` command.

SOPs can open compatible [agents-config](https://github.com/OverseedAI/agents-config) folders. SOPs never runs Git on your setup folder. Keep your setup folder and private data outside this public repository. The CLI name leaves `sops` available for the independent [SOPS secrets tool](https://getsops.io/).

[Feature spec](docs/specs/desktop.md) · [Platform and CLI](docs/specs/platform.md) · [Engineering rules](AGENTS.md) · [Release checks](docs/specs/desktop.md#release-checks) · [Signing and publishing](docs/maintainers.md)

## Feedback

[Open an issue](https://github.com/OverseedAI/SOPs/issues/new) with the task you wanted to do, the screen you started from and what happened. Use fictional examples. Keep real instructions, credentials, machine names and logs private.

## License

SOPs is licensed under the [MIT License](LICENSE).
