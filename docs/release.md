## Looker 0.14.2

- Open a locked BitLocker USB drive from a folder to bring up the Windows unlock prompt. Use Unlock to retry.
- Choose a download destination from Looker. With one supported browser Save As dialog open, press Win + E, browse to a folder, click Save here, then confirm Save in the browser dialog.
- Looker now checks GitHub Releases and verifies signed installers before applying updates when idle. You can turn automatic updates off in Settings.

### Windows 10 and 11 · x64

Install Looker-0.14.2-x64-Setup.exe once over your previous Looker installation. Earlier builds cannot update themselves. Existing folder preferences are retained.

The installer has a detached Minisign signature for Looker updates, not a Windows Authenticode certificate. Windows may show an unknown publisher warning. See the attached SHA256SUMS.txt and the project README for details.
