<p align="center">
  <img src="assets/icon.svg" width="88" height="88" alt="Tidyclick icon">
</p>

<h1 align="center">Tidyclick</h1>

<p align="center">
  A modern <b>Windows context menu manager</b> for the Windows 11 and classic right-click menus.<br>
  See the menu change as you edit it, know which app added every entry, and undo anything in one click.
</p>

<p align="center">
  English · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
    <img src="docs/screenshot-light.png" alt="Tidyclick main window: right-click entries grouped by app, with a live preview of the Windows 11 context menu">
  </picture>
</p>

<p align="center">
  <img src="docs/demo.gif" width="720" alt="Turning one entry off in the list and another right in the menu preview, applying, and undoing one of them from Snapshots">
</p>

## Why

Every app you install adds a few lines to your right-click menu, and Windows 11 split that menu in two: the new short menu and the classic one behind **Show more options**. The November 2026 update changes it again: entries from apps move into **App extensions**, and the classic menu takes <kbd>Shift</kbd> + right-click. Tidyclick puts all of it in one place.

- **Live preview.** A faithful copy of the right-click menu sits next to the list and updates as you flip switches. You can also turn entries off right in the menu. Nothing is written until you apply.
- **Grouped by the app that added it.** Every entry shows its source app, publisher and icon, so you know what is safe to turn off.
- **Shows what slows the menu down.** Measures on your PC how long each extension holds the menu up, and says so next to the slow ones. Entries left behind by uninstalled apps are marked too.
- **Shows when entries come back.** If an app update or a Windows upgrade turns something back on that you turned off, its row says when you had turned it off.
- **Windows 11 and classic menus together.** Packaged app menus (the new menu), classic verbs and shell extensions, the **New** and **Send to** submenus and menus for specific file types live in one list, with a layer tag on each.
- **Entries other tools turned off.** Entries hidden by tools such as ContextMenuManager show up too, and can be turned back on.
- **Add your own.** Add an "Open with …" entry for files, images, folders, the desktop or drives, and remove it again in one click.
- **Undo anything.** Every apply is saved as a snapshot. Undo a single change, or roll everything back to any earlier point, and undo the rollback too.
- **Nothing gets deleted.** Tidyclick only uses the switches Windows already has, and records the exact previous value of everything it writes.
- **Fast to drive from the keyboard.** <kbd>Ctrl</kbd>+<kbd>K</kbd> searches entries, apps, file types and actions; <kbd>Ctrl</kbd>+<kbd>F</kbd> filters the list; arrow keys and <kbd>Space</kbd> flip switches one by one; <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes a change back; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> applies; <kbd>Ctrl</kbd>+<kbd>H</kbd> opens Snapshots.
- **One switch for the classic menu.** Make Windows 11 open the full classic menu by default, and switch back any time. It also covers the new menu that Windows has been rolling out since November 2026, where the usual registry tweak stops working.
- **English and Chinese.** Follows the Windows display language, or choose in Settings.

## How it works

| Entry type | How Tidyclick turns it off | Admin rights |
| --- | --- | --- |
| Classic verbs (`shell\<verb>`) | Adds an empty `LegacyDisable` value at the verb's place under `HKEY_CURRENT_USER`. For verbs registered for all users, that key holds nothing else, so the entry is hidden for you only | No |
| Classic shell extensions (`shellex\ContextMenuHandlers`) | Adds the handler's CLSID to the current user's `Shell Extensions\Blocked` list | No |
| Windows 11 packaged menus (`IExplorerCommand` in MSIX apps) | Same blocked list, by the command's CLSID | No |
| **New** submenu (`ShellNew`) | Renames the file type's `ShellNew` key to `-ShellNew` | Only for file types registered for all users |
| **Send to** submenu | Hides the shortcut in your `SendTo` folder | No |
| Classic menu by default (Windows 11) | Creates `HKCU\Software\Classes\CLSID\{86ca1aa0-…}\InprocServer32` and the same key for `{51668040-…}`, the menu from the November 2026 update, each with an empty default value | No |

Turning an entry back on removes exactly what was added. History is kept in `%APPDATA%\io.github.astarxi.tidyclick\history.json`, and the state at the first scan is kept as a baseline you can always return to from **Snapshots**.

If you start Tidyclick as administrator with another account's password, it still edits the menus of the person signed in, not the administrator account's.

## Download

Get the latest build from [Releases](../../releases):

- `Tidyclick_<version>_x64-setup.exe` installs for the current user, no admin rights needed.
- `Tidyclick_<version>_x64-portable.exe` runs without installing.
- `SHA256SUMS.txt` lists the checksums.

Runs on Windows 11 and Windows 10 (x64). Windows 10 needs the [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/), which most PCs already have through Microsoft Edge.

**"Windows protected your PC".** Builds are not code-signed yet, so SmartScreen may stop the first launch. Choose **More info**, then **Run anyway**. You can compare the file's checksum with `SHA256SUMS.txt` first: `Get-FileHash .\Tidyclick_<version>_x64-setup.exe`.

**Uninstalling.** The uninstaller asks whether to put the menus back the way they were before you first used Tidyclick, if anything differs. For the portable build, do this yourself before deleting it: **Snapshots** → **Back to the start**.

**Privacy.** Tidyclick sends nothing about you or your PC anywhere. The only network request is the optional check for a new version, which asks `api.github.com` for this repository's latest release at most once a day; turn it off in Settings.

If Tidyclick ever closes unexpectedly, the reason is written to `%LOCALAPPDATA%\io.github.astarxi.tidyclick\logs\crash.log`.

## Build from source

Requirements: Windows 10/11, [Node.js](https://nodejs.org) 22+, [Rust](https://rustup.rs) stable, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) (Microsoft C++ Build Tools and WebView2, which ships with Windows 11).

```powershell
npm install
npm run tauri dev      # run the app
npm run tauri build    # build the installer into target\release\bundle\nsis
```

Working on the UI only? `npm run dev` opens it in any browser at http://localhost:5173 with sample data, on any OS.

## Releasing

1. Bump the version in `src-tauri/tauri.conf.json`, `package.json` and the workspace `Cargo.toml`.
2. Commit, then tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
3. The Release workflow builds both files, writes `SHA256SUMS.txt` and opens a draft release. Check it on GitHub and publish.

The engine has tests that run anywhere against an in-memory registry:

```sh
cargo test -p tidyclick-core
```

## Project layout

```
src/                  React UI (Vite, Tailwind CSS, Motion, Zustand)
  components/         Hand-drawn controls: switch, segmented control, scroll area, tooltip, icons
  features/           Main view, live preview, command palette, history, settings
  lib/                Types, store, Tauri bridge and the in-browser mock backend
src-tauri/            Tauri shell: window, commands
crates/tidyclick-core Engine: scan, apply, snapshots and undo (platform-independent)
  src/win/            Windows registry, shell extensions, packaged apps, New and Send to
  tests/              Tests against the real registry, run in throwaway CI machines
```

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately, as described in [SECURITY.md](SECURITY.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE). The interface bundles the Inter typeface and a subset of Noto Sans SC, both under the [SIL Open Font License 1.1](src/assets/fonts/OFL.txt).
