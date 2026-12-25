# Contributing to Tidyclick

Thanks for helping. Issues and pull requests are welcome in English or Chinese (欢迎用中文提问题和 PR).

## Before you start

Tidyclick edits the Windows registry, so a mistake can change someone's right-click menu. Two rules follow from that:

- **Test against sample data or a throwaway machine.** `npm run dev` runs the whole interface in a browser with sample data and never touches the registry. When you run the real app on your own PC, only apply changes you are ready to undo from Snapshots.
- **Every write must be undoable.** The engine records the previous value of everything it writes, and the tests check that undo puts every value back exactly. New kinds of menu entries need the same.

## Setting up

Requirements: Windows 10 or 11, [Node.js](https://nodejs.org) 22+, [Rust](https://rustup.rs) stable, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) (Microsoft C++ Build Tools, and WebView2, which ships with Windows 11).

```powershell
npm install
npm run dev            # the interface in a browser, with sample data (works on any OS)
npm run tauri dev      # the real app
```

## Checks

Run these before opening a pull request. CI runs the same ones.

```powershell
npm test                                         # interface tests, including the translation check
npm run build                                    # type check and build the interface
cargo test -p tidyclick-core                     # engine tests against an in-memory registry
cargo clippy --workspace --all-targets -- -D warnings
```

`crates/tidyclick-core/tests/real_registry.rs` writes the real registry and asks the shell what the menu shows. It only runs in CI, in throwaway Windows Server 2022 and 2025 machines. It is skipped unless `TIDYCLICK_REGISTRY_TESTS=1` is set; please do not set it on your own PC.

To see what Tidyclick finds on a PC without opening its window, run `tidyclick.exe --scan-to=report.json`. It only reads, and it can run while Tidyclick is open. The report lists the software and file paths on that PC, so look through it before you share it.

## Where things live

| Folder | What it is |
| --- | --- |
| `src/` | React interface. `features/` holds the main view, preview, command palette, snapshots and settings |
| `src/lib/locales/en.ts` | English text. Interface strings are written in Chinese inside `t()`, and this file translates them |
| `src-tauri/` | Tauri shell: window, commands, uninstall hook |
| `crates/tidyclick-core/` | Engine: scan, apply, snapshots and undo. Platform-independent, tested with an in-memory registry |
| `crates/tidyclick-core/src/win/` | Windows registry, shell extensions, packaged apps, New and Send To menus |

## Translations

Interface text is written once, in Chinese, wrapped in `t('…')`. Add the English version to `src/lib/locales/en.ts` with the same key. `npm test` fails if a string has no translation or its `{placeholders}` don't match. Text that comes from the engine (history titles, error messages) is matched in the same file by exact text or by `EN_PATTERNS`.

## Pull requests

- Keep each pull request to one change, and say which Windows version you tried it on.
- Describe what a user will notice, not only what the code does.
- Screenshots help for interface changes; take them with `npm run dev` so they show sample data, not your own menus.
