// Checks what happens to the real window: it comes back where it was left, and closing it with changes
// that are not applied yet asks first. Changes nothing in the menus. Run by .github/workflows/ci.yml.
//
//   node scripts/window-check.mjs <path to tidyclick.exe>
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openApp, sleep } from './app.mjs';

const exe = process.argv[2];
const helper = join(dirname(fileURLToPath(import.meta.url)), 'window-check.ps1');
const win = (pid, what) => execFileSync('pwsh', ['-NoProfile', '-File', helper, '-Id', String(pid), '-Do', what], { encoding: 'utf8' }).trim();
const problems = [];
const expect = (ok, text) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${text}`);
  if (!ok) problems.push(text);
};
const gone = async (app) => {
  for (let i = 0; i < 40 && app.exited() === null; i++) await sleep(250);
  return app.exited() !== null;
};
const dialog = `document.querySelector('[role=alertdialog]')`;
const button = (text) => `[...document.querySelectorAll('[role=alertdialog] button')].find((b) => b.textContent.trim() === '${text}')`;

let app = await openApp(exe);
await app.evaluate(`localStorage.setItem('tidyclick.lang', 'en'); localStorage.setItem('tidyclick.checkUpdates', 'false'); localStorage.setItem('tidyclick.welcomed', '1'); true`);
const left = win(app.pid, 'move');
win(app.pid, 'close');
expect(await gone(app), 'closes at once when nothing is waiting');

app = await openApp(exe);
const back = win(app.pid, 'rect');
expect(back === left, `opens where it was left: ${left}, now ${back}`);

// A switch flipped but not applied: closing asks, Cancel keeps the window, Close without applying closes it
const flip = `document.querySelector('main [role=switch]')`;
await app.waitFor(flip);
await app.click(flip, 'a switch');
await sleep(500);
win(app.pid, 'close');
await app.waitFor(dialog, 5000).catch(() => {});
expect(await app.evaluate(`!!${dialog}`), 'asks before closing with a change that is not applied');
await app.click(button('Cancel'), 'Cancel');
await sleep(800);
expect(app.exited() === null && !(await app.evaluate(`!!${dialog}`)), 'Cancel keeps the window open');
win(app.pid, 'maximize');
win(app.pid, 'close');
await app.waitFor(dialog, 5000).catch(() => {});
await app.click(button('Close without applying'), 'Close without applying').catch((e) => problems.push(e.message));
expect(await gone(app), 'Close without applying closes the window');

app = await openApp(exe);
expect(win(app.pid, 'rect').endsWith('True'), 'opens maximized after it was closed maximized');
app.close();

if (problems.length) {
  console.error(`\n${problems.length} problem(s)`);
  process.exit(1);
}
process.exit(0);
