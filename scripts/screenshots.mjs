// Takes the README screenshots and the demo GIF frames from the real app, with the real right-click
// menus of a throwaway GitHub Actions machine (.github/workflows/screenshots.yml).
// The demo applies a change and undoes it, so it refuses to run anywhere but GitHub Actions.
//
//   node scripts/screenshots.mjs <path to tidyclick.exe> <output folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openApp, sleep } from './app.mjs';

const [exe, out = 'shots'] = process.argv.slice(2);
mkdirSync(join(out, 'frames'), { recursive: true });
const { send, evaluate, waitFor, close, on } = await openApp(exe, { onFail: diagnose });

/** 1280 × 800 like the app's default window, whatever the machine's screen size */
const viewport = (scale) => send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: scale, mobile: false });

async function open({ lang, theme }) {
  // A clean machine has few apps of its own, so unfold Windows' group (folded by default) to fill the list
  await evaluate(`localStorage.setItem('tidyclick.lang', '${lang}'); localStorage.setItem('tidyclick.theme', '${theme}'); localStorage.setItem('tidyclick.checkUpdates', 'false'); localStorage.setItem('tidyclick.welcomed', '1'); localStorage.setItem('tidyclick.groups', '{"windows":true}'); true`);
  await send('Page.reload');
  await sleep(500);
  await waitFor(`document.querySelectorAll('[data-item] [role=switch]').length > 0`);
  await evaluate(`document.fonts.ready.then(() => true)`);
  // Windows generates the real menus a moment after the scan, and the names come from them
  await waitFor(`window.__TAURI_INTERNALS__.invoke('cached_scan').then((s) => Object.keys(s?.classicRows ?? {}).length > 0)`);
  // The machine's mouse pointer may sit over a row and show its hover state: move it to an empty corner
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1275, y: 795 });
  await sleep(1500); // icons and entrance animations
}

// ---- Screenshots: light and dark, in English and Chinese ----
await viewport(2);
for (const lang of ['en', 'zh']) {
  for (const theme of ['light', 'dark']) {
    await open({ lang, theme });
    const file = join(out, `screenshot-${theme}${lang === 'zh' ? '.zh-CN' : ''}.png`);
    const { data } = await send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(file, Buffer.from(data, 'base64'));
    console.log('saved', file);
  }
}

// ---- Demo: turn one entry off in the list and one in the menu, apply, then undo one from Snapshots ----
await viewport(1);
await open({ lang: 'en', theme: 'dark' });

// The recording has no mouse pointer of its own, so draw one that follows the real events
await evaluate(`(() => {
  const el = document.createElement('div');
  el.innerHTML = '<svg width="22" height="22" viewBox="0 0 24 24"><path d="M5 2.5v17l4.4-4.1 2.8 6.4 3.1-1.4-2.8-6.2 6-.5z" fill="#fff" stroke="#000" stroke-width="1.4" stroke-linejoin="round"/></svg>';
  el.style.cssText = 'position:fixed;left:0;top:0;z-index:99999;pointer-events:none;transition:scale .12s;transform-origin:4px 3px';
  document.body.append(el);
  addEventListener('pointermove', (e) => (el.style.translate = (e.clientX - 5) + 'px ' + (e.clientY - 3) + 'px'), true);
  addEventListener('pointerdown', () => (el.style.scale = '0.82'), true);
  addEventListener('pointerup', () => (el.style.scale = '1'), true);
  return true;
})()`);
let at = { x: 640, y: 420 };
const move = async (to, ms = 650) => {
  const from = at;
  const steps = Math.round(ms / 16);
  for (let i = 1; i <= steps; i++) {
    const t = i / steps;
    const ease = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
    at = { x: from.x + (to.x - from.x) * ease, y: from.y + (to.y - from.y) * ease };
    await send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at });
    await sleep(8);
  }
};
/** Moves the pointer to the middle of an element, like a person would */
const point = async (finder, what) => {
  const spot = await evaluate(`(() => { const r = (${finder})?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  if (!spot) throw new Error(`Could not find ${what}`);
  await move(spot);
};
const press = async (finder, what) => {
  await point(finder, what);
  await sleep(180);
  await send('Input.dispatchMouseEvent', { type: 'mousePressed', ...at, button: 'left', clickCount: 1 });
  await sleep(90);
  await send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at, button: 'left', clickCount: 1 });
};
const button = (text) => `[...document.querySelectorAll('button, [role=radio]')].find((e) => e.textContent.trim() === '${text}')`;

const frames = [];
on('Page.screencastFrame', ({ data, metadata, sessionId }) => {
  const name = `f${String(frames.length).padStart(4, '0')}.png`;
  writeFileSync(join(out, 'frames', name), Buffer.from(data, 'base64'));
  frames.push({ name, t: metadata.timestamp });
  send('Page.screencastFrameAck', { sessionId }).catch(() => {});
});
await send('Page.startScreencast', { format: 'png', maxWidth: 1280, maxHeight: 800 });
await sleep(1200);

await press(button('Show more options'), 'the classic preview tab');
await sleep(1000);

// Two entries that are switched on and show in the preview, so the change is visible
const picks = await evaluate(`(() => {
  const live = [...document.querySelectorAll('aside[aria-label="Live preview"] .menu-off')].map((e) => e.getAttribute('aria-label'));
  return [...document.querySelectorAll('[data-item]')].flatMap((row) => {
    const sw = row.querySelector('[role=switch]');
    const name = sw?.getAttribute('aria-label');
    const off = name && live.find((l) => l.includes(name));
    return sw?.getAttribute('aria-checked') === 'true' && off ? [{ item: row.dataset.item, off }] : [];
  });
})()`);
if (picks.length < 2) throw new Error('Could not find two entries shown in the preview');
const [first, second] = picks;
console.log('demo entries:', first.item, second.item);
await press(`[...document.querySelectorAll('[data-item]')].find((e) => e.dataset.item === ${JSON.stringify(first.item)})?.querySelector('[role=switch]')`, `the switch of ${first.item}`);
await sleep(1300);
await press(`[...document.querySelectorAll('aside .menu-off')].find((e) => e.getAttribute('aria-label') === ${JSON.stringify(second.off)})`, `the cross of ${second.item} in the preview`);
await sleep(700);
await press(button('Apply'), 'Apply');
await sleep(2200);
await press(`document.querySelector('[data-scene=history]')`, 'Snapshots');
await sleep(1500);
await press(button('Undo'), 'an Undo button in Snapshots');
await sleep(1800);
await press(`document.querySelector('[data-scene=file]')`, 'the page Files');
await sleep(1500);
await send('Page.stopScreencast');

// ffmpeg's concat list: each frame stays until the next one arrived
const list = frames.map((f, i) => `file '${f.name}'\nduration ${((frames[i + 1]?.t ?? f.t + 1.5) - f.t).toFixed(3)}`);
list.push(`file '${frames.at(-1).name}'`);
writeFileSync(join(out, 'frames', 'list.txt'), list.join('\n') + '\n');
console.log(`${frames.length} frames over ${(frames.at(-1).t - frames[0].t).toFixed(1)} s`);

close();
process.exit(0);

/** What is running and what is on screen, while the app is still open */
function diagnose() {
  const ps = `
    Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'tidyclick|msedgewebview2' } | Format-List ProcessId, ParentProcessId, Name, CommandLine
    Get-Process | Where-Object { $_.MainWindowTitle } | Format-Table Id, ProcessName, MainWindowTitle -AutoSize
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($img).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $img.Save('${join(process.cwd(), out, 'desktop-during.png')}')`;
  try {
    console.log(execFileSync('powershell', ['-NoProfile', '-Command', ps], { encoding: 'utf8' }));
  } catch (e) {
    console.log('diagnose failed:', e.message);
  }
}
