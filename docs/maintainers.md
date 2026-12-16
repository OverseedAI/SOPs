# Signing SOPs

[Build locally](preview.md#build-the-packages) · [Manual release checks](specs/desktop.md#release-checks)

The official publisher is **Overseed AI Inc.** Keep all signing material outside the public checkout. The desktop updater has a distinct key for the SOPs project. Publisher signing lets the operating system verify the initial installer. The updater signature verifies a specific package and its announced version on subsequent installs.

## Mac signing

Use the organization's Apple Developer team. The Account Holder creates a [Developer ID Application certificate](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/) with a [certificate signing request](https://developer.apple.com/help/account/certificates/create-a-certificate-signing-request/) from the signing Mac. Keep the matching key in its login Keychain.

Use Xcode, both Apple Rust targets and the pinned pnpm toolchain. Set `APPLE_ACCOUNT_EMAIL` to the sign-in email of an Apple Account authorized to notarize for the organization. This can be an existing account after a [membership conversion](https://developer.apple.com/help/account/membership/updating-your-account-information/). Its email can differ from the company contact address. If the identity is already installed, omit the certificate path.

```sh
pnpm signing:setup "$APPLE_ACCOUNT_EMAIL" "/path/to/developerID_application.cer"
pnpm signing:check
pnpm release:mac "$OUTPUT"
```

Apple’s notary tool prompts for an [app-specific password](https://support.apple.com/en-ca/102654) from the same Apple Account. Enter it only at the secure prompt. The script discovers the team from a valid company Developer ID Application identity and asks Apple to validate access before storing the `OverseedAI-<team ID>` profile. It stops on a missing or ambiguous identity and ignores ambient Apple credentials during bundling.

After a membership conversion, confirm that Apple lists the organization and issue the company certificate before releasing. Verification checks both the team ID and the certificate’s exact publisher name on the app and disk image. An older individual certificate fails even if the team ID stayed the same.

The command builds a universal app, submits it to Apple, attaches the notarization ticket, and packages it in a disk image with an Applications shortcut. It signs and notarizes the disk image too. Release files are under `$OUTPUT/macos`. Use an empty output location. For a local-only build run `pnpm release:mac "$OUTPUT" --local` to apply an ad hoc signature and skip Apple services.

Back up the certificate and private key together as an encrypted PKCS#12 file in the company vault. Renew the certificate on the same team before expiry. If you maintain a fork, use your own app identifier, publisher, signing keys, assets and release URLs.

## Prepare a version

Use one fresh output folder outside the checkout. Keep the same commit across all builds. Set the version in the Cargo workspace, lockfile, Tauri configuration and package.json. Use a new version such as `0.2.0-preview.2` or `0.2.0` for each release. A signed replacement for an already installed private build also needs a higher version. Write short plain-text notes in `docs/releases/<version>.md`. The update dialog displays this text.

Keep the private Tauri updater key at `~/.tauri/sops-updater.key` on the signing Mac, with the matching public file alongside it. To use another location set `SOPS_UPDATE_KEY_PATH`. Supply `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through a secret manager if the key needs one. Only the public half belongs in `src-tauri/tauri.conf.json`. Keep an encrypted backup off the signing computer with separately recoverable decryption credentials. Losing the signing key would require existing users to reinstall manually.

## Collect installers

Use the [Mac build](#mac-signing) above. Run the Docker command for each Linux architecture on a matching builder, then collect both packages directories on the signing Mac. For a rehearsal the Windows Docker build is sufficient.

```sh
SOPS_BUILD_DIR="$OUTPUT/linux-x64" docker compose run --rm --build linux
SOPS_BUILD_DIR="$OUTPUT/linux-arm64" docker compose run --rm --build linux
SOPS_BUILD_DIR="$OUTPUT/windows" docker compose run --rm --build windows
```

For distribution, use a Windows x64 builder with a company Authenticode identity. Configure Tauri’s `bundle.windows.signCommand` in a local configuration file and sign the executable and installer during the build. Keep credentials out of the configuration. Run `pnpm desktop --ci --bundles nsis --config <local-config.json> -- --locked`. Put the signed installer in `$OUTPUT/windows/packages/SOPs_<version>_x64-setup.exe`. Verify the publisher on Windows and test installation with a standard user account.

## Check and publish

Run these commands from the project root on the signing Mac with Docker running. Use Node.js 24 and the pinned pnpm and Tauri tools. To try the full packaging flow without access to any release keys, run the rehearsal against the local builds.

```sh
pnpm release:rehearse "$OUTPUT"
```

The rehearsal uses a throwaway key. It checks Linux versions, package types, update signatures and version binding. Its files stay in `rehearsal-<version>` and cannot be published with the release command. To stage official packages, run the following after publisher signing.

```sh
pnpm release:stage "$OUTPUT"
```

Staging checks both publisher identities and Mac notarization. It signs the universal Mac update archive, Windows installer and both AppImages. Review the download table in `release-<version>/release-notes.md` and the installers, signatures, `latest.json` and `SHA256SUMS` in `release-<version>/assets`. Run the [manual checks](specs/desktop.md#release-checks) including an update from the previous version. Keep the staging directory intact until publication is verified.

The next command publishes a public GitHub release. Use an authenticated GitHub CLI and Git with write access to the repository. Push the reviewed source commit first.

```sh
pnpm release:publish "$OUTPUT"
```

The release command rechecks the staged files, verifies GitHub’s SHA-256 digests and advances the feeds on the [updates branch](https://github.com/OverseedAI/SOPs/tree/updates) with a regular Git push. A preview goes only to Preview. A stable release also reaches Preview if it is newer. No channel moves backward. The existing branch started with empty feeds. It carries no user configuration.

If the release is public but the feed push failed, run `pnpm release:retry-feed "$OUTPUT"` at the same commit with the same staged files. This verifies the existing release and retries the feed update. Never reuse a tag or force-push a feed. Verify the published version from an older install using **Manage → Check for app updates**.
