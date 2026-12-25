// Checks the preview in the real app against the context menus Windows generated: every line of the
// real menu must be there with the same text and the same icon. Run by .github/workflows/ci.yml.
//
//   node scripts/preview-check.mjs <path to tidyclick.exe>
import { openApp, sleep } from './app.mjs';

const { send, evaluate, waitFor, click, close } = await openApp(process.argv[2]);
const scan = () => evaluate(`window.__TAURI_INTERNALS__.invoke('cached_scan')`);
const PAGES = { file: 'Files', folder: 'Folders', background: 'Desktop & background', image: 'Images', drive: 'Drives' };

await evaluate(`localStorage.setItem('tidyclick.lang', 'en'); localStorage.setItem('tidyclick.checkUpdates', 'false'); localStorage.setItem('tidyclick.welcomed', '1'); true`);
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 1600, deviceScaleFactor: 1, mobile: false });

const problems = [];
// The first start has no earlier scan to show; the second one starts from the saved scan, like on a PC in use
for (const start of ['first start', 'second start']) {
  await send('Page.reload');
  await sleep(500);
  await waitFor(`document.querySelectorAll('[data-item] [role=switch]').length > 0`);
  // Windows generates the menus a few seconds after the scan
  const before = (await scan())?.scannedAt ?? 0;
  let now = null;
  for (let i = 0; i < 60 && !(now?.scannedAt >= before && Object.keys(now?.classicRows ?? {}).length === 5); i++) {
    await sleep(1000);
    now = await scan();
  }
  if (!Object.keys(now?.classicRows ?? {}).length) throw new Error('Windows generated no menu');
  await sleep(6000);
  now = await scan();
  const items = new Map(now.items.map((i) => [i.id, i]));

  // Ticks in the desktop's View menu follow these
  if (!now.desktop?.iconSize) problems.push(`${start}: no view settings of the desktop`);
  console.log(`${start}: the desktop shows ${JSON.stringify(now.desktop)}`);

  // Windows' own rows show the icons this very Windows keeps on disk
  if (now.os.win11) {
    const icons = Object.keys(now.menuIcons ?? {});
    console.log(`${start}: ${icons.length} menu icons read from Windows, "Open" has one for ${Object.entries(now.openIcons ?? {}).filter(([, v]) => v).map(([k]) => k).join(', ') || 'nothing'}`);
    const drawn = ['cut', 'copy', 'rename', 'share', 'delete', 'openwith', 'favorite', 'zip', 'copypath', 'props', 'newtab', 'newwin', 'pin', 'pinstart', 'format', 'view', 'sort', 'refresh', 'new', 'display', 'personalize', 'more'].filter((k) => !icons.includes(k));
    if (drawn.length) problems.push(`${start}: Windows has no picture for ${drawn.join(', ')}`);
    if (icons.length < 30) problems.push(`${start}: only read these menu icons from Windows: ${icons.join(', ')}`);
    if (!now.openIcons?.folder) problems.push(`${start}: no icon for "Open" on a folder`);
  }

  for (const [scene, label] of Object.entries(PAGES)) {
    await click(`document.querySelector('[data-scene=${scene}]')`, `the page ${label}`);
    await sleep(700);
    await click(`[...document.querySelectorAll('[role=radio]')].find((e) => e.textContent.trim() === 'Show more options')`, 'the classic preview tab');
    await sleep(1500);
    const shown = await evaluate(`[...document.querySelectorAll('aside[aria-label="Live preview"] .menu-row')].map((r) => ({ label: r.querySelector('.strike')?.textContent ?? '', icon: r.querySelector('[data-pic] img')?.src ?? null, line: !!r.querySelector('[data-pic] svg') }))`);
    const rows = (now.classicRows[scene] ?? []).filter((r) => !r.sep && !r.extended && (!r.item || items.get(r.item)?.enabled !== false));
    const real = rows.some((r) => r.icon);
    const left = [...shown];
    for (const r of rows) {
      const at = left.findIndex((s) => s.label === r.label);
      const it = r.item ? `${r.item} (${items.get(r.item)?.source.name})` : 'Windows';
      if (at < 0) {
        problems.push(`${start}, ${label}: "${r.label}" of ${it} is missing`);
        continue;
      }
      const [s] = left.splice(at, 1);
      if (r.icon ? s.icon !== r.icon : real && !r.drawn && (s.icon || s.line)) problems.push(`${start}, ${label}: "${r.label}" of ${it} has ${s.icon ? 'another icon' : 'no icon'}, the menu has ${r.icon ? 'its own' : 'none'}`);
    }
    console.log(`${start}, ${label}: ${rows.length} lines in the menu, ${rows.filter((r) => r.icon).length} with icons; only in the preview: ${left.map((s) => s.label).join(' | ') || 'none'}`);
    const named = (id) => `${items.get(id)?.name} (${items.get(id)?.source.name}, ${items.get(id)?.kind})`;
    if (start === 'first start') for (const r of rows.filter((r) => r.item)) console.log(`    ${r.label}  ←  ${named(r.item)}${r.icon ? ', icon' : ''}`);
    // Packaged entries load in the background, so the menu Windows hands over can lack them. The preview adds those
    const late = now.items.filter((i) => i.kind === 'packaged' && i.enabled && !i.stateFailed && i.scenes.includes(scene) && !i.fileTypes.length && !i.hiddenIn?.includes(scene) && !rows.some((r) => r.item === i.id));
    if (late.length) console.log(`    not in the menu Windows gave: ${late.map((i) => named(i.id)).join(' | ')}`);
    for (const i of late) if (!shown.some((s) => s.label.replace(/\s*\(\w\)$/, '') === (i.titles?.[scene] ?? i.name))) problems.push(`${start}, ${label}: ${named(i.id)} is missing`);
  }
}
close();
if (problems.length) {
  console.log(`\n${problems.length} differences:\n${problems.join('\n')}`);
  process.exit(1);
}
console.log('\nThe preview matches the real menus.');
process.exit(0);
