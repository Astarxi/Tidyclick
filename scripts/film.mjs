// Films the demo for the README, one frame at a time: the page's clock only moves when a picture has
// been taken, so every frame of every animation is there, however slow the machine is. A live recording
// only has what a throwaway machine without a graphics card manages to draw in time.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const FPS = 60;
const FRAME = 1000 / FPS;

/**
 * Replaces the page's clock, before any of its own code runs. Until stop() it follows the real time;
 * from then on step() moves it, with everything that hangs on it: timers, animation frames, CSS
 * transitions and Web Animations.
 */
const CLOCK = `(() => {
  const real = { now: performance.now.bind(performance), raf: requestAnimationFrame.bind(window), timeout: setTimeout.bind(window), interval: setInterval.bind(window) };
  let now = real.now(), live = true, seq = 1;
  let frames = new Map();
  const timers = new Map(), playing = new Map();
  performance.now = () => (live ? (now = real.now()) : now);
  window.requestAnimationFrame = (f) => (frames.set(++seq, f), seq);
  window.cancelAnimationFrame = (id) => void frames.delete(id);
  const later = (f, ms, args, every) => (timers.set(++seq, { f, args, at: performance.now() + (+ms || 0), every: every && Math.max(4, +ms || 0) }), seq);
  window.setTimeout = (f, ms, ...args) => later(f, ms, args, false);
  window.setInterval = (f, ms, ...args) => later(f, ms, args, true);
  window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);

  const run = (f, args) => { try { typeof f === 'function' ? f(...args) : 0; } catch (e) { real.timeout(() => { throw e; }); } };
  const ring = (to) => {
    for (;;) {
      const due = [...timers].filter(([, t]) => t.at <= to).sort((a, b) => a[1].at - b[1].at || a[0] - b[0])[0];
      if (!due) return;
      const [id, t] = due;
      if (!live) now = Math.max(now, t.at);
      if (t.every) t.at += t.every;
      else timers.delete(id);
      run(t.f, t.args);
    }
  };
  const draw = () => {
    const all = frames;
    frames = new Map();
    for (const f of all.values()) run(f, [now]);
  };
  // The animation library says when an animation began, on this clock. The browser would take that for the real
  // time, and end the animation at once
  const start = Object.getOwnPropertyDescriptor(Animation.prototype, 'startTime');
  Object.defineProperty(Animation.prototype, 'startTime', {
    ...start,
    get() { return live || !playing.has(this) ? start.get.call(this) : playing.get(this); },
    set(at) {
      if (live || at === null) return start.set.call(this, at);
      this.pause();
      this.currentTime = now - at;
      playing.set(this, +at);
    },
  });
  /** Holds every animation at the time the clock shows. One that has just begun starts from here */
  const hold = () => {
    for (const a of document.getAnimations()) {
      if (playing.has(a) || a.playState === 'finished') continue;
      const at = +a.currentTime || 0;
      a.pause();
      playing.set(a, now - (live ? at : 0));
    }
    for (const [a, since] of playing) {
      const end = a.effect?.getComputedTiming().endTime;
      if (a.playState === 'idle' || end === undefined) playing.delete(a);
      else if (now - since >= end) playing.delete(a), a.finish();
      else a.currentTime = now - since;
    }
  };
  const tick = () => { if (live) { now = real.now(); draw(); real.raf(tick); } };
  real.raf(tick);
  real.interval(() => live && ring(real.now()), 4);

  const rest = () => new Promise((done) => real.timeout(done, 0));
  const shown = () => new Promise((done) => real.raf(() => real.raf(done)));
  window.__film = {
    stop() { now = real.now(); hold(); live = false; return true; },
    /** What the page answers to (a click, a reply from the app) has to show in the same frame */
    async step(ms) {
      await rest();
      const to = now + ms;
      ring(to);
      now = to;
      hold();
      draw();
      await rest();
      hold();
      await shown();
      return true;
    },
  };
})()`;

/** The recording has no mouse pointer of its own, so draw one that follows the real events */
const POINTER = `(() => {
  const el = document.createElement('div');
  el.innerHTML = '<svg width="22" height="22" viewBox="0 0 24 24"><path d="M5 2.5v17l4.4-4.1 2.8 6.4 3.1-1.4-2.8-6.2 6-.5z" fill="#fff" stroke="#000" stroke-width="1.4" stroke-linejoin="round"/></svg>';
  el.style.cssText = 'position:fixed;left:0;top:0;z-index:99999;pointer-events:none;transition:scale .12s;transform-origin:4px 3px';
  document.body.append(el);
  addEventListener('pointermove', (e) => (el.style.translate = (e.clientX - 5) + 'px ' + (e.clientY - 3) + 'px'), true);
  addEventListener('pointerdown', () => (el.style.scale = '0.82'), true);
  addEventListener('pointerup', () => (el.style.scale = '1'), true);
  return true;
})()`;

/** Call before the page that will be filmed is loaded */
export async function prepare(send) {
  // Throwaway machines have Windows' animations off, and the app respects that: turn them on for the page
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] });
  await send('Page.addScriptToEvaluateOnNewDocument', { source: CLOCK });
}

/** Turns one entry off in the list and one in the menu, applies, then undoes one from Snapshots */
export async function film({ send, evaluate }, dir) {
  mkdirSync(dir, { recursive: true });
  if (await evaluate(`matchMedia('(prefers-reduced-motion: reduce)').matches`)) throw new Error('Animations are off in the page');
  await evaluate(POINTER);
  await evaluate('window.__film.stop()');

  let count = 0;
  const shoot = async () => {
    await evaluate(`window.__film.step(${FRAME})`);
    const { data } = await send('Page.captureScreenshot', { format: 'png', optimizeForSpeed: true });
    writeFileSync(join(dir, `f${String(count++).padStart(5, '0')}.png`), Buffer.from(data, 'base64'));
  };
  const wait = async (ms) => {
    for (let n = Math.round(ms / FRAME); n > 0; n--) await shoot();
  };

  let at = { x: 640, y: 420 };
  const mouse = (type, more) => send('Input.dispatchMouseEvent', { type, ...at, ...more });
  /** Moves the pointer to the middle of an element, like a person would: further takes longer, with a soft start and end */
  const point = async (finder, what) => {
    const to = await evaluate(`(() => { const r = (${finder})?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    if (!to) throw new Error(`Could not find ${what}`);
    const from = at;
    const steps = Math.round((420 + 0.45 * Math.hypot(to.x - from.x, to.y - from.y)) / FRAME);
    for (let i = 1; i <= steps; i++) {
      const t = i / steps;
      const ease = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
      at = { x: from.x + (to.x - from.x) * ease, y: from.y + (to.y - from.y) * ease };
      await mouse('mouseMoved');
      await shoot();
    }
  };
  const press = async (finder, what) => {
    await point(finder, what);
    await wait(180);
    await mouse('mousePressed', { button: 'left', clickCount: 1 });
    await wait(100);
    await mouse('mouseReleased', { button: 'left', clickCount: 1 });
  };
  const button = (text) => `[...document.querySelectorAll('button, [role=radio]')].find((e) => e.textContent.trim() === '${text}')`;

  await mouse('mouseMoved');
  await wait(900);
  await press(button('Show more options'), 'the classic preview tab');
  await wait(1100);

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
  await wait(1300);
  await press(`[...document.querySelectorAll('aside .menu-off')].find((e) => e.getAttribute('aria-label') === ${JSON.stringify(second.off)})`, `the cross of ${second.item} in the preview`);
  await wait(900);
  await press(button('Apply'), 'Apply');
  await wait(2000);
  await press(`document.querySelector('[data-scene=history]')`, 'Snapshots');
  await wait(1200);
  await press(button('Undo'), 'an Undo button in Snapshots');
  await wait(1500);
  await press(`document.querySelector('[data-scene=file]')`, 'the page Files');
  await wait(1500);
  console.log(`${count} frames, ${(count / FPS).toFixed(1)} s at ${FPS} frames a second`);
  return count;
}
