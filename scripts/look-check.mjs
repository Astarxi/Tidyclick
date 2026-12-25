// Things that only show while something moves or a key is pressed, so no still picture catches them:
//  - the highlight under the chosen option stays on it while the panel is dragged wider and the window grows
//  - no focus ring appears around a place that was clicked with the mouse
//  - turning an item off in its details leaves the menu in the preview where it is: only the rows below slide up,
//    and the bottom edge comes along with them
//  - going from page to page, the icon being right-clicked and the corner of the menu stay where they are,
//    although a longer menu is drawn smaller
//  - a page is there at once: its title, first row, preview header and menu neither move nor fade in, and its
//    list starts at the top, also after the preview made another list scroll to an item
//  - going from the Windows 11 menu to the one behind "Show more options" and back, the same menu grows and shrinks:
//    its height and size pass through the sizes between, its corner stays, and no row shows outside of it
//  - a submenu grows out of its row and fades away again
//  - the dialog for adding an item grows and shrinks in small steps when a note comes and goes, buttons included
//  - at the end of a list little room is left below the last row, and the scroll bar is between the rows and the
//    edge, clear of the round corner; the bar at the bottom never covers the row that was just switched, and the
//    list stays where it is when that bar goes away
//  - the bar at the bottom rises in an animation the browser runs by itself, so it does not stall while the list is redrawn
// Changes nothing in the menus: the switch is flipped back and nothing is applied. Run by .github/workflows/ci.yml.
//
//   node scripts/look-check.mjs <path to tidyclick.exe>
import { pathToFileURL } from 'node:url';
import { openApp, sleep } from './app.mjs';

/** Watches every highlight until `watch.stop()`: how far it strayed from its option while the choice stayed the same */
const WATCH = `(() => {
  const seen = new Map();
  let worst = 0, frames = 0, on = true;
  const tick = () => {
    if (!on) return;
    frames++;
    for (const thumb of document.querySelectorAll('[data-thumb]')) {
      const option = thumb.parentElement;
      const group = option.closest('[role=radiogroup], nav, section');
      if (seen.get(group)?.option !== option) seen.set(group, { option, since: performance.now() });
      if (performance.now() - seen.get(group).since < 900) continue; // still sliding here from the last choice
      const a = option.getBoundingClientRect(), b = thumb.getBoundingClientRect();
      worst = Math.max(worst, ...['left', 'right', 'top', 'bottom'].map((s) => Math.abs(a[s] - b[s])));
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  window.__watch = { stop: () => ((on = false), { thumbs: document.querySelectorAll('[data-thumb]').length, frames, worst: Math.round(worst * 10) / 10 }) };
  return true;
})()`;

/** Where the menu's first row, last row and bottom edge are on every frame until `ms` have passed since the click */
const FOLD = (ms) => `new Promise((done) => {
  const rows = [...document.querySelectorAll('.menu-row')], face = document.querySelector('.menu-face');
  const top = () => rows[0].getBoundingClientRect().top, last = () => rows.at(-1).getBoundingClientRect().bottom, edge = () => face.getBoundingClientRect().bottom;
  const start = { top: top(), last: last(), edge: edge() };
  const out = { frames: 0, top: 0, apart: 0, back: 0, last: 0, rises: false };
  let before = 0;
  const t0 = performance.now();
  const tick = () => {
    out.frames++;
    const moved = start.last - last();
    out.top = Math.max(out.top, Math.abs(top() - start.top));
    out.apart = Math.max(out.apart, Math.abs(moved - (start.edge - edge())));
    out.back = Math.max(out.back, before - moved);
    out.last = before = moved;
    const bar = document.querySelector('.island')?.parentElement;
    if (bar?.getAnimations().some((a) => a.effect.getKeyframes().some((k) => k.transform))) out.rises = true;
    if (performance.now() - t0 < ${ms}) requestAnimationFrame(tick);
    else done(out);
  };
  requestAnimationFrame(tick);
  document.querySelector('.well section [role=switch]').click();
})`;

/** Opens each page in turn and follows the icon, its name and the menu's corner on every frame */
const PAGES = `(async () => {
  const spots = [], zooms = new Set();
  let frames = 0, blank = 0;
  const canvas = document.querySelector('.preview-canvas');
  const look = () => {
    frames++;
    const at = canvas.getBoundingClientRect(), menu = canvas.querySelector('.menu-face').getBoundingClientRect();
    let seen = 0;
    for (const s of canvas.querySelectorAll('[data-sample]')) {
      const icon = s.children[0].getBoundingClientRect(), name = s.children[1].getBoundingClientRect();
      seen = Math.max(seen, Number(getComputedStyle(s).opacity));
      spots.push([icon.left - at.left, icon.top - at.top, icon.width, name.left + name.width / 2 - at.left, name.top - at.top, menu.left - at.left, menu.top - at.top]);
    }
    if (seen < 0.4) blank++;
  };
  for (const page of document.querySelectorAll('[data-scene]:not([data-scene=history])')) {
    page.click();
    const t0 = performance.now();
    while (performance.now() - t0 < 700) {
      await new Promise(requestAnimationFrame);
      look();
    }
    zooms.add(canvas.querySelector('.canvas-zoom .tabular').textContent);
  }
  const off = spots[0].map((_, i) => Math.max(...spots.map((s) => s[i])) - Math.min(...spots.map((s) => s[i])));
  return { frames, blank, zooms: [...zooms], off: Math.round(Math.max(...off) * 10) / 10 };
})()`;

/**
 * First makes a list scroll by choosing the last item of the menu in the preview, then opens each page in turn.
 * From its second frame on, nothing of a page may move or change its opacity, and its list has to be at the top.
 */
const SWAPS = `(async () => {
  const frame = () => new Promise(requestAnimationFrame);
  const wait = async (ms) => { const t0 = performance.now(); while (performance.now() - t0 < ms) await frame(); };
  const list = () => document.querySelector('main [data-viewport]');
  const shade = (el) => { let o = 1; for (let e = el; e; e = e.parentElement) o *= Number(getComputedStyle(e).opacity); return o; };
  const parts = () => ({
    title: document.querySelector('main header h1'), row: document.querySelector('main [data-item]'),
    head: document.querySelector('.canvas-head').lastElementChild, menu: document.querySelector('.menu-row'),
  });
  document.querySelector('[data-scene=file]').click();
  await wait(500);
  [...document.querySelectorAll('.menu-row')].filter((r) => r.dataset.live === 'true').at(-1)?.click();
  await wait(1200);
  const out = { scrolled: list().scrollTop, pages: 0, frames: 0, moved: 0, faded: 0, low: 0, where: '' };
  document.querySelector('.well section') && dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  for (const name of ['folder', 'background', 'image', 'drive', 'file', 'folder']) {
    document.querySelector('[data-scene=' + name + ']').click();
    await frame();
    await frame();
    const first = {};
    out.pages++;
    const t0 = performance.now();
    while (performance.now() - t0 < 600) {
      out.frames++;
      out.low = Math.max(out.low, list().scrollTop);
      for (const [k, el] of Object.entries(parts())) {
        if (!el) continue;
        const r = el.getBoundingClientRect(), now = [r.left, r.top, shade(el)];
        first[k] ??= now;
        const off = Math.max(Math.abs(now[0] - first[k][0]), Math.abs(now[1] - first[k][1]));
        if (off > out.moved) Object.assign(out, { moved: off, where: name + ' ' + k });
        if (now[2] < 0.99 && 1 - now[2] > out.faded) Object.assign(out, { faded: 1 - now[2], where: name + ' ' + k });
      }
      await frame();
    }
  }
  return out;
})()`;

/** Chooses the other menu on the tabs and follows the menu on every frame while it grows or shrinks */
const UNFOLD = `new Promise((done) => {
  const canvas = document.querySelector('.preview-canvas'), menu = canvas.querySelector('.menu-face');
  const look = () => {
    const f = canvas.querySelector('.menu-face'), r = f.getBoundingClientRect(), clip = f.parentElement.querySelector('.menu-clip')?.getBoundingClientRect();
    return { h: f.offsetHeight, w: r.width, x: r.left, y: r.top, out: clip ? Math.abs(r.bottom - clip.bottom) : 999 };
  };
  const seen = [look()], t0 = performance.now();
  const tick = () => {
    seen.push(look());
    if (performance.now() - t0 < 900) return requestAnimationFrame(tick);
    const a = seen[0], z = seen.at(-1);
    const between = (k) => new Set(seen.filter((s) => Math.min(a[k], z[k]) + 0.5 < s[k] && s[k] < Math.max(a[k], z[k]) - 0.5).map((s) => Math.round(s[k]))).size;
    const jump = (k) => Math.max(...seen.slice(1).map((s, i) => Math.abs(s[k] - seen[i][k])));
    const far = (k) => Math.max(...seen.map((s) => Math.abs(s[k] - a[k])));
    done({ same: menu.isConnected, frames: seen.length, from: a.h, to: z.h, heights: between('h'), zoom: Math.abs(z.w - a.w), jump: jump('w'), corner: Math.max(far('x'), far('y')), out: Math.max(...seen.map((s) => s.out)) });
  };
  document.querySelector('.canvas-tabs [role=radio][aria-checked=false]').click();
  requestAnimationFrame(tick);
})`;

/** Follows a submenu for a second: in how many sizes and shades it was seen, and whether it is there at the end */
const FLYOUT = `new Promise((done) => {
  const sizes = new Set(), shades = new Set(), t0 = performance.now();
  const tick = () => {
    const f = document.querySelector('.menu-face[data-solid=true]');
    if (f) {
      sizes.add(Math.round(f.getBoundingClientRect().width * 10));
      let o = 1;
      for (let e = f; e; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
      shades.add(Math.round(o * 100));
    }
    if (performance.now() - t0 < 1000) requestAnimationFrame(tick);
    else done({ sizes: sizes.size, shades: shades.size, there: !!f });
  };
  requestAnimationFrame(tick);
})`;

/** Clicks `button` and follows the height of `box` and the place of `below` for a while */
const GROW = (box, below, button) => `new Promise((done) => {
  const el = document.querySelector('${box}'), next = document.querySelector('${below}');
  const look = () => [el.getBoundingClientRect().height, next.getBoundingClientRect().top];
  const seen = [look()], t0 = performance.now();
  const tick = () => {
    seen.push(look());
    if (performance.now() - t0 < 800) return requestAnimationFrame(tick);
    const step = (k) => Math.max(...seen.slice(1).map((s, i) => Math.abs(s[k] - seen[i][k])));
    done({ by: seen.at(-1)[0] - seen[0][0], heights: new Set(seen.map((s) => Math.round(s[0]))).size, step: Math.max(step(0), step(1)), frames: seen.length });
  };
  document.querySelector('${button}').click();
  requestAnimationFrame(tick);
})`;

/** Where the list, its last row, its scroll bar and the bar at the bottom are. `row`: the last one that has a switch */
const END = `(() => {
  const box = document.querySelector('main [data-viewport]'), r = box.getBoundingClientRect();
  const rows = [...box.querySelectorAll('.row')], own = rows.filter((x) => x.querySelector('[role=switch]')).at(-1);
  const last = rows.at(-1).getBoundingClientRect(), thumb = box.parentElement.querySelector(':scope > .scroll-bar .scroll-thumb').getBoundingClientRect();
  const bar = document.querySelector('.island')?.getBoundingClientRect(), knob = own.querySelector('[role=switch]').getBoundingClientRect();
  return { top: box.scrollTop, scrolls: box.scrollHeight > box.clientHeight + 1, room: r.bottom - last.bottom, gap: thumb.left - last.right, edge: r.right - thumb.right, corner: r.bottom - thumb.bottom, clear: bar ? bar.top - own.getBoundingClientRect().bottom : null, knob: [knob.x + knob.width / 2, knob.y + knob.height / 2] };
})()`;

/** How far the middle of each name in the list is from the middle of its switch */
const LEVEL = `(() => {
  const mid = (r) => r.top + r.height / 2;
  let rows = 0, worst = 0, where = '';
  for (const row of document.querySelectorAll('main [data-item]')) {
    const name = row.querySelector('.row-main .truncate'), knob = row.querySelector('[role=switch]');
    if (!name || !knob) continue;
    rows++;
    const off = Math.abs(mid(name.getBoundingClientRect()) - mid(knob.getBoundingClientRect()));
    if (off > worst) [worst, where] = [off, name.textContent];
  }
  return { rows, worst: Math.round(worst * 10) / 10, where };
})()`;

/** The line around the preview, wherever it is drawn: the canvas itself or the layer over the panel */
const RING = `(() => {
  const canvas = document.querySelector('.preview-canvas');
  return JSON.stringify([document.activeElement === canvas, getComputedStyle(canvas).outlineStyle, getComputedStyle(canvas.closest('.well'), '::after').boxShadow]);
})()`;

const middle = (selector, dy) => `(() => { const r = document.querySelector('${selector}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + ${dy}]; })()`;

export async function lookCheck({ send, evaluate, waitFor }, expect, resize) {
  const mouse = (type, x, y, buttons) => send('Input.dispatchMouseEvent', { type, x, y, button: buttons || type === 'mouseReleased' ? 'left' : 'none', buttons, clickCount: type === 'mouseMoved' ? 0 : 1 });
  const key = async (k, code, n) => {
    await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: k, code, windowsVirtualKeyCode: n });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code, windowsVirtualKeyCode: n });
    await sleep(300);
  };

  // Whether or not there is a note beside it, a name is level with its switch
  const level = await evaluate(LEVEL);
  expect(level.rows > 5 && level.worst <= 1.5, `names are level with their switches (${level.rows} rows, at most ${level.worst} px off${level.worst > 1.5 ? `: ${level.where}` : ''})`);

  await evaluate(WATCH);
  await sleep(1000);
  const [x, y] = await evaluate(middle('[role=separator]', 200));
  await mouse('mousePressed', x, y, 1);
  for (const to of [-90, 30]) {
    for (let i = 1; i <= 12; i++) {
      await mouse('mouseMoved', x + (to * i) / 12, y, 1);
      await sleep(16);
    }
  }
  await mouse('mouseReleased', x + 30, y, 0);
  await sleep(300);
  await resize(1440, 900);
  await sleep(900);
  const { thumbs, frames, worst } = await evaluate('window.__watch.stop()');
  expect(thumbs >= 2 && frames > 30 && worst <= 1, `highlights stay on the chosen option while the panel and the window change size (${thumbs} of them, ${frames} frames, at most ${worst} px off)`);

  const plain = JSON.parse(await evaluate(RING));
  const [cx] = await evaluate(middle('.preview-canvas', 0));
  const [, cy] = await evaluate(`(() => { const r = document.querySelector('.preview-canvas').getBoundingClientRect(); return [0, r.bottom - 6]; })()`);
  await mouse('mousePressed', cx, cy, 1);
  await mouse('mouseReleased', cx, cy, 0);
  await key('Shift', 'ShiftLeft', 16);
  const clicked = JSON.parse(await evaluate(RING));
  expect(clicked[0] && clicked[1] === plain[1] && clicked[2] === plain[2], `no focus ring after a click and a key: ${clicked}`);
  // Walking there with the keyboard still shows it, or the check above would prove nothing
  await key('ArrowLeft', 'ArrowLeft', 37);
  const walked = JSON.parse(await evaluate(RING));
  expect(walked[0] && walked[2] !== plain[2], `a focus ring when walking with the keyboard: ${walked}`);

  // Low enough that the longer menus have to be drawn smaller: this is where the icon used to jump
  await resize(1200, 520);
  await sleep(600);
  const p = await evaluate(PAGES);
  expect(p.zooms.length > 1 && p.off <= 1 && !p.blank, `the icon and the corner of the menu stay put from page to page (${p.frames} frames, menus at ${p.zooms.join(', ')}, at most ${p.off} px off, ${p.blank} frames without an icon)`);
  await evaluate(`document.querySelector('[data-scene=file]').click()`);

  const w = await evaluate(SWAPS);
  const off = (v) => Math.round(v * 100) / 100;
  expect(w.scrolled > 0, `choosing an item in the menu scrolls the list to it (${off(w.scrolled)} px)`);
  expect(w.moved <= 0.5 && w.faded <= 0.01, `a page is there at once (${w.pages} pages, ${w.frames} frames, moved ${off(w.moved)} px, faded ${off(w.faded)}${w.where && `, ${w.where}`})`);
  expect(w.low === 0, `every page starts at the top of its list (at most ${off(w.low)} px down)`);

  // The window is still low here, so the longer menu also has to get smaller on the way
  await evaluate(`document.querySelector('[data-scene=file]').click()`);
  await sleep(600);
  for (const way of ['opens', 'closes']) {
    const u = await evaluate(UNFOLD);
    const smooth = u.same && u.heights >= 6 && u.jump <= Math.max(4, u.zoom * 0.5);
    expect(smooth && u.corner <= 1 && u.out <= 2, `the menu ${way} smoothly from ${u.from} to ${u.to} px (${u.frames} frames, ${u.heights} heights between, drawn ${off(u.zoom)} px narrower or wider in steps of at most ${off(u.jump)} px, corner moved ${off(u.corner)} px, rows cut off within ${off(u.out)} px of the edge)`);
  }

  await resize(1200, 760);
  await evaluate(`document.querySelector('[data-scene=background]').click()`);
  await sleep(600);
  const row = await evaluate(`(() => { const r = [...document.querySelectorAll('.menu-row')].find((r) => /^(New|新建)$/.test(r.textContent.trim()))?.getBoundingClientRect(); return r && [r.x + 60, r.y + r.height / 2]; })()`);
  expect(!!row, 'the desktop has a row for New');
  if (row) {
    const opening = evaluate(FLYOUT);
    await mouse('mouseMoved', row[0] - 8, row[1], 0);
    await mouse('mouseMoved', row[0], row[1], 0);
    const o = await opening;
    const closing = evaluate(FLYOUT);
    await mouse('mouseMoved', 20, 20, 0);
    const c = await closing;
    expect(o.there && o.sizes >= 5 && o.shades >= 3, `a submenu grows out of its row (${o.sizes} sizes, ${o.shades} shades)`);
    expect(!c.there && c.shades >= 3, `and fades away (${c.sizes} sizes, ${c.shades} shades)`);
  }

  await evaluate(`document.querySelector('[data-scene=file]').click()`);
  await sleep(600);

  const px = (v) => Math.round(v * 10) / 10;
  await evaluate(`[...document.querySelectorAll('main header button')].find((b) => /^(Add|添加)/.test(b.textContent.trim())).click()`);
  await sleep(900);
  await evaluate(`(() => { const d = document.querySelector('[role=dialog]'); d.id = 'check-box'; d.querySelector('[type=submit]').id = 'check-below'; d.querySelectorAll('[role=group] button')[2].id = 'check-button'; })()`);
  for (const way of ['grows', 'shrinks']) {
    const g = await evaluate(GROW('#check-box', '#check-below', '#check-button'));
    expect(Math.abs(g.by) > 10 && g.heights >= 6 && g.step <= Math.abs(g.by) * 0.4, `the dialog for adding an item ${way} smoothly (by ${px(g.by)} px, ${g.heights} heights in ${g.frames} frames, at most ${px(g.step)} px at once)`);
  }
  await key('Escape', 'Escape', 27);

  await evaluate(`document.querySelector('[data-scene=all]').click()`);
  await sleep(600);
  await evaluate(`document.querySelector('main [data-viewport]').scrollTop = 1e6`);
  await sleep(700);
  const e = await evaluate(END);
  expect(e.scrolls && e.room <= 40, `no big gap below the last row (${px(e.room)} px)`);
  expect(e.gap >= 0 && e.edge >= 1 && e.corner >= 12, `the scroll bar is beside the rows, not on them (${px(e.gap)} px), and clear of the corner (${px(e.corner)} px)`);
  await mouse('mousePressed', ...e.knob, 1);
  await mouse('mouseReleased', ...e.knob, 0);
  await sleep(1300);
  const c = await evaluate(END);
  expect(c.clear >= 0, `the bar at the bottom does not cover the row that was switched (${px(c.clear)} px between them)`);
  await mouse('mousePressed', ...c.knob, 1);
  await mouse('mouseReleased', ...c.knob, 0);
  await sleep(1200);
  const g = await evaluate(END);
  expect(g.clear === null && Math.abs(g.top - c.top) <= 0.5, `the list stays put when the bar goes away (${px(g.top - c.top)} px)`);
  await evaluate(`document.querySelector('[data-scene=file]').click()`);
  await sleep(600);

  // So low that the menu does not fit above the details: this is where it used to jump
  await resize(1000, 600);
  await sleep(600);
  // An item that can be turned off, not the last row: the last row has to be there to see it slide
  const pick = `[...document.querySelectorAll('.menu-row')].slice(1, -1).find((r) => r.dataset.live === 'true')`;
  if (!(await evaluate(`!!${pick}`))) {
    await evaluate(`document.querySelector('.canvas-tabs [role=radio][aria-checked=false]')?.click()`);
    await sleep(900);
  }
  await evaluate(`${pick}.click()`);
  await waitFor(`document.querySelector('.well section [role=switch]')`);
  await sleep(900);
  const f = await evaluate(FOLD(1700));
  expect(f.last > 10 && f.top <= 0.5 && f.apart <= 1.5 && f.back <= 1.5, `the menu stays put while a row leaves it (${f.frames} frames: first row moved ${px(f.top)} px, rows below slid ${px(f.last)} px, bottom edge at most ${px(f.apart)} px apart from them)`);
  expect(f.rises, 'the bar at the bottom rises by itself');
  await evaluate(`document.querySelector('.well section [role=switch]').click()`);
  await sleep(1200);
  expect(await evaluate(`!document.querySelector('.island')`), 'flipping it back leaves nothing to apply');
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const problems = [];
  const app = await openApp(process.argv[2]);
  await app.evaluate(`localStorage.setItem('tidyclick.lang', 'en'); localStorage.setItem('tidyclick.checkUpdates', 'false'); localStorage.setItem('tidyclick.welcomed', '1'); true`);
  const resize = (width, height) => app.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await resize(1000, 700);
  // Animations are turned off on the test machines. The app respects that, and then nothing here would move
  const still = `matchMedia('(prefers-reduced-motion: reduce)').matches`;
  console.log(`Animations are ${(await app.evaluate(still)) ? 'off on this machine, turned on for the page' : 'on'}`);
  await app.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] });
  await app.send('Page.reload');
  await sleep(500);
  await app.waitFor(`!${still}`);
  await app.waitFor(`document.querySelector('main [role=switch]') && document.querySelector('.menu-row')`);
  await sleep(1200);
  await lookCheck(
    app,
    (ok, text) => {
      console.log(`${ok ? 'ok  ' : 'FAIL'} ${text}`);
      if (!ok) problems.push(text);
    },
    resize,
  );
  app.close();
  if (problems.length) console.error(`\n${problems.length} problem(s)`);
  process.exit(problems.length ? 1 : 0);
}
