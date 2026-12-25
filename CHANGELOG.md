# Changelog

All notable changes to Tidyclick are listed here. Versions follow [Semantic Versioning](https://semver.org).

## 0.2.0 (2026-12-25)

The first public release.

### Menus

- Manage classic verbs, classic shell extensions, Windows 11 packaged-app menus, the **New** submenu, the **Send to** submenu and menus for specific file types, all in one list grouped by the app that added them.
- Readable names for common Windows entries and shell extensions, the app's own icon when an entry has none, and the original registry name as a second line.
- Works for any app, without a list of known ones: names and icons come from the menu Windows really shows, then from the app each entry belongs to. When neither is certain, the entry gets a neutral letter icon instead of another program's.
- App icons that are all white or all black get a contrasting backdrop, so they stay visible in both themes.
- Entries turned off by other tools (such as ContextMenuManager) are listed and can be turned back on.
- Turning off an entry registered for all users only hides it for you, and needs no admin rights.
- Add your own "Open with …" entries for files, images, folders, the desktop background or drives, and remove them again.
- **All apps** lists every entry in one place, and each app has one switch for all of its entries. Entries for certain file types say which ones, right in the row.
- Search for a file type, such as `.zip`, to find the entries made for it.
- The row of an entry says what is worth knowing about it: the app is gone, something turned it back on after you turned it off, or it holds the menu up (measured on your PC).
- Filter each page by on, off or text.
- Details for each entry, next to the preview: where it shows and when a change takes effect, with registry location, program and CLSID folded away under **Technical details**, with copy, **Open in Registry Editor** and **Show in folder**.
- An entry registered twice by its app, for the new and the classic menu, has the same name in both places.
- Names stay readable in a narrow window; the notes beside them give way first.
- The classic menu switch keeps working with the menu that Windows has been rolling out since November 2026. If that update already took your classic menu away, Tidyclick says so and brings it back with one click.

### Preview

- The preview is live: click an entry in the menu to see its details, or turn it off right there. The list and the menu highlight each other.
- Hover **New**, **Send to** or an app's submenu to open it, and turn entries off right there.
- A count of the rows in the menu, and how many you have saved.
- Live preview of the Windows 11 and classic menus, for a sample file of the right type, including entries shown only with <kbd>Shift</kbd> and the classic menu when it is the default.
- The classic menu is the one Windows generates on your PC, with the same text, order and icons, including packaged entries that Windows loads late.
- When an app registers the same line twice and shows it once (Notepad++), turning that line off in the preview turns off both, so it stays gone.
- Flip a switch in the list and the preview strikes that line out before it goes, switching to the menu the line is in. A dot marks the other menu when it changed too.
- On PCs with the menu from the November 2026 update, the preview follows its default layout: app entries under **App extensions**, and the classic menu on <kbd>Shift</kbd> + right-click.
- Folders, drives and the desktop show the same commands and quick icons as the real Windows 11 menu. **View** has the icon size and options your desktop uses now ticked.
- Windows' own rows (**Cut**, **Open with**, **View**…) show the icons of your Windows, read from your PC, and **Open** has the icon of the app that opens the file.
- An app that puts different commands in different places (Bandizip) shows the right text in each.
- Going from page to page swaps the list and the menu in place: nothing slides, and the list starts at the top.
- **Show more options** unfolds the menu you are looking at: it grows, and the rows both menus share slide to their new place.
- Each entry says where else it disappears when you turn it off (files, folders, drives…).

### Safety and undo

- Review changes before applying, take back single ones, step back and forward with <kbd>Ctrl</kbd>+<kbd>Z</kbd> and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>, and undo right after applying.
- Snapshots are a timeline grouped by day.
- Every change is written to a journal first: if Tidyclick or Windows stops halfway, the next start rolls it back.
- Closing the window with changes that are not applied yet asks first.
- Undo checks that nothing else changed the same setting in the meantime and asks before overwriting it.
- File Explorer is only restarted when you ask, after a warning about open folder windows and running copies.
- When a change needs File Explorer to restart, one bar says so on every page, and that your PC itself stays on.
- Only one Tidyclick runs at a time.
- When elevated with another administrator's password, Tidyclick still edits the menus, Send To folder and history of the person signed in.
- Uninstalling offers to put the menus back the way they were before Tidyclick was first used.
- A crash log and an error message instead of closing silently.

### Everything else

- The first launch explains above the list what the switches do and how to take a change back.
- Settings links to the menu page in Windows Settings on PCs that have it.
- Opens instantly with the last scan, then refreshes in the background, and again when you come back to the window after a while.
- Optional check for a new version on GitHub at startup, at most once a day.
- English interface; follows the Windows display language, or choose in Settings.
- The window opens where you left it, at the same size.
- Works in half of a screen: the sidebar folds into icons, and the details move over the list.
- Snap layouts on the maximize button in Windows 11.
- Smoother transitions and a faster list, with every name level with its switch. Dialogs and cards grow and shrink with what is in them.
- Builds are attached to GitHub Releases with SHA-256 checksums, as an installer and a portable exe.
