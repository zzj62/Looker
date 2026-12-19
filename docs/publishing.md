# Publishing Looker updates

Build the Windows installer with the packaging command in the README. Keep the Cargo version, Inno Setup version and asset filenames in sync. Edit `docs/release.md` before packaging.

On the maintainer's Windows account, run `pwsh -File tools/finder/sign.ps1`. The script reads a user-protected key outside the checkout. The release tool verifies both signatures against the public key in `crates/app/src/update_sig.rs`. Never publish the signing key. Keep a separate secure backup. A new key requires a transition release trusted by the previous key.

Create a draft GitHub release tagged `v<version>` on the tested commit. Upload the following artifacts together before publishing.

- `Looker-<version>-x64-Setup.exe`, its `.minisig` and `.sha256` files
- `Looker-<version>-notes.md` and its `.minisig`
- `SHA256SUMS.txt`

Verify GitHub's uploaded SHA-256 digests before publishing the draft. The client checks the signature over the installer bytes, filename and version before running the installer. Minisign is separate from Windows Authenticode.

Fork maintainers should use their own repository and key. On a fresh Windows account without a signing key, `tools/finder/sign.ps1 -Initialize` creates a key protected by Windows DPAPI and prints the public key. Configure it in the fork before building the first release.
