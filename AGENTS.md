# Working on SOPs

Read the [desktop spec](docs/specs/desktop.md) before changing behavior. Keep the [screen designs](docs/design/README.md) and the spec in sync.

## Product

- Design for someone who has never used a terminal. Installation, pairing, preview, recovery and everyday edits must work from the desktop app.
- Build the desktop app with Tauri 2 and Rust for macOS, Windows and Linux. The optional CLI and the desktop app call the same Rust code. Keep platform differences at the edges.
- Protect local drafts and existing files. Use fictional examples and disposable folders during development. Never test against a real agent profile.

## Code

- Write self-documenting code. Choose precise names, small functions, explicit types and straightforward control flow.
- Do not write code comments, including inline, block or documentation comments. This applies to tests too. If code needs an explanation, simplify it. Record design decisions in Markdown.

## Tests

- Write only fast, deterministic tests. Aim for milliseconds per case and a few seconds for the whole suite after compilation.
- Every new test must catch a distinct failure. Extend an existing case where possible. Remove redundant coverage as behavior changes.
- Use small local fixtures and controlled clocks. No sleeps, network calls, installed agents, desktop launches, external services or real computers in the automated suite.
- Measure the whole suite after changing tests. Fix slow cases before merging. Keep installation, accessibility, resource measurements and multi-computer walkthroughs in the manual release checklist.
