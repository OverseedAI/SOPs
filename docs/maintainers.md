# Signing SOPs

[Build locally](preview.md#build-the-packages) · [Manual release checks](specs/desktop.md#release-checks)

The official publisher is **Overseed AI Inc.** Keep all signing material outside the public checkout. The desktop updater has a distinct key for the SOPs project. Publisher signing lets the operating system verify the initial installer. The updater signature verifies a specific package and its announced version on subsequent installs.

## Mac signing

Use the organization's Apple Developer team. The Account Holder creates a [Developer ID Application certificate](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/) with a [certificate signing request](https://developer.apple.com/help/account/certificates/create-a-certificate-signing-request/) from the signing Mac. Keep the matching key in its login Keychain.

Use Xcode, both Apple Rust targets and the pinned pnpm toolchain. On the signing Mac run the setup command with the work Apple Account and downloaded certificate. If the identity is already installed, omit the certificate path.

```sh
pnpm signing:setup "$WORK_APPLE_ACCOUNT" "/path/to/developerID_application.cer"
pnpm signing:check
pnpm release:mac "$OUTPUT"
```

Apple’s notary tool prompts for an [app-specific password](https://support.apple.com/en-ca/102654). Enter it only at the secure prompt. The profile is named `OverseedAI-<team ID>`. The script discovers the team from a valid Developer ID Application identity for the company. It stops on a missing or ambiguous identity, checks the profile and ignores ambient Apple credentials during bundling.

The command builds a universal app, submits it to Apple, attaches the notarization ticket, and packages it in a disk image with an Applications shortcut. It signs and notarizes the disk image too. Release files are under `$OUTPUT/macos`. Use an empty output location. For a local-only build run `pnpm release:mac "$OUTPUT" --local` to apply an ad hoc signature and skip Apple services.

Back up the certificate and private key together as an encrypted PKCS#12 file in the company vault. Renew the certificate on the same team before expiry. If you maintain a fork, use your own app identifier, publisher, signing keys, assets and release URLs.
