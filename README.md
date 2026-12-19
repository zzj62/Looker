<p align="center"><img src="crates/app/assets/brand/arke.svg" width="112" alt="Looker folder with an eye"></p>

<h1 align="center">Looker</h1>
<p align="center">A native Rust file manager for Windows 10 and 11 · x64</p>
<p align="center"><a href="https://github.com/zzj62/Looker/releases/latest"><strong>Download the Windows installer</strong></a> · <a href="LICENSE">AGPL-3.0-only</a></p>

Looker opens folders with **Win + E**. Browse in Details, Icons, Columns or Gallery, switch views for individual folders, and preview files without leaving the keyboard. The interface uses GPUI and Direct3D, without WebView2.

![Looker in dark mode showing a gallery of color studies](docs/gallery.png)

### Language

Looker starts in English by default. Choose **Settings → General → Language** to switch between English, Español, Русский, 简体中文 and 日本語. The change applies immediately and is saved for the next launch. New profiles use the language chosen in setup.

![The five languages in Settings](docs/language.png)

### Details view

![Looker in light mode with folder details, favorites and tags](docs/details.png)

### Install

Download **Looker-0.14.4-x64-Setup.exe** from [Releases](https://github.com/zzj62/Looker/releases/latest). This build is unsigned. Compare its SHA-256 with the checksum in the release before running it.

- If you have Arke or Arke Finder, uninstall it first and keep your settings. Both use the same Windows folder handler and the same profile at `%APPDATA%\Arke`. Back up that directory before switching.
- Setup installs Looker for the current user, enables opening folders and drives, registers Win + E and starts Looker in the background at sign-in. These options can be changed in Settings. Windows still handles its desktop and system dialogs.
- Remove Looker from Windows Settings → Apps to restore the previous folder associations. Setup keeps your preferences. Automatic updates are enabled from 0.14.2 onwards.

### Encrypted USB drives

Open a locked BitLocker drive from a folder in Looker to show the Windows unlock prompt. Only Windows handles the password. If you cancel, use **Unlock** on the drive page to retry.

### Open and Save As

Windows handles **Open** and **Save As** by default, including on upgrade from 0.14.3. To opt in, enable **Use Looker for Open and Save As** in **Settings → Integration** and keep Looker running in the background. When a supported Windows file dialog opens, Looker comes forward automatically. Select a local file and choose **Open**, or browse to a folder, edit the filename and choose **Save**. The calling app still validates the result and handles overwrite prompts. Choose **Use Windows** for file type options or the original dialog.

Looker recognizes one standard desktop dialog at a time by its controls and localized action button. The original window can appear briefly. Looker only reacts when the dialog comes to the foreground. If it stays in the background or loses focus during detection, use the Windows dialog. Custom dialogs, elevated apps, network paths, automatic downloads without prompts and portable mode are outside this integration.

### Automatic updates

Looker checks [GitHub Releases](https://github.com/zzj62/Looker/releases) about once an hour. It verifies the installer with the embedded Looker public key before installation. It waits during file operations and while windows are open. Change **Update automatically** in **Settings → About and updates**. Install the latest setup manually once if you are upgrading from 0.14.1 or earlier.

### Build from source

Use Windows x64, Visual Studio Build Tools with Desktop development with C++, a Windows SDK, rustup with the pinned Rust toolchain, PowerShell 7 and Inno Setup 7. From the repository root run

```powershell
pwsh -File tools/finder/package.ps1 -Compiler "C:\path\to\ISCC.exe"
```

The installer and checksum appear in `dist`. The workspace retains upstream crate names. The packaging script stages the application as `looker.exe`. To test the profile migration in an isolated temporary directory run

```powershell
cargo test --locked --manifest-path tools/finder/setup-profile/Cargo.toml
```

### Credits

Looker is an independent fork of [Arke](https://github.com/Koimsurai/Arke) 0.14.0 by Koimsurai and contributors. Changes include the Finder-style layout, glass rendering, list and selection behavior, Gallery, labels, saved filters, folder view memory, the Looker icon and Windows installer. See [NOTICE](NOTICE), [LICENSE](LICENSE), [third-party licenses](THIRD_PARTY_LICENSES.md) and [notices](THIRD_PARTY_NOTICES.md). The inherited changelogs describe upstream history.
