// Takes the README screenshots and the frames of the demo from the real app, with the real right-click
// menus of a throwaway GitHub Actions machine (.github/workflows/screenshots.yml).
// The demo applies a change and undoes it, so it refuses to run anywhere but GitHub Actions.
//
//   node scripts/screenshots.mjs <path to tidyclick.exe> <output folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openApp, sleep } from './app.mjs';
import { film, prepare } from './film.mjs';

const [exe, out = 'shots'] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const { send, evaluate, waitFor, close } = await openApp(exe, { onFail: diagnose });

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
await prepare(send);
await open({ lang: 'en', theme: 'dark' });

await film({ send, evaluate }, join(out, 'frames'));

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
