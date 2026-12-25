// Opens the real app and talks to its WebView2 over the Chrome DevTools Protocol. Needs nothing but
// Node 22. Used by the scripts that run in throwaway GitHub Actions machines.
import { execFileSync, spawn } from 'node:child_process';
import { basename } from 'node:path';

const PORT = 9334;
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function openApp(exe, { onFail } = {}) {
  if (process.env.GITHUB_ACTIONS !== 'true') {
    console.error('This script opens a debug port in the app. It only runs in a throwaway GitHub Actions machine.');
    process.exit(1);
  }
  // The runner is elevated, and WebView2 ignores its environment variables then: open the port by policy
  for (const root of ['HKLM', 'HKCU']) {
    execFileSync('reg', ['add', `${root}\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments`, '/v', basename(exe), '/t', 'REG_SZ', '/d', `--remote-debugging-port=${PORT}`, '/f'], { stdio: 'ignore' });
  }
  const app = spawn(exe, [], { stdio: 'inherit' });
  let exited = null;
  app.on('exit', (code) => (exited = code));

  let target;
  let lastError = '';
  for (let i = 0; i < 120 && !target; i++) {
    if (exited !== null) throw new Error(`Tidyclick exited with code ${exited} before its window opened`);
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
      target = list.find((t) => t.type === 'page' && /^https?:/.test(t.url));
    } catch (e) {
      lastError = String(e.cause ?? e);
    }
    if (!target) await sleep(500);
  }
  if (!target) {
    onFail?.();
    throw new Error(`No page on the WebView2 debug port after 60 s (${lastError || 'no page yet'})`);
  }

  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  let seq = 0;
  const waiting = new Map();
  const listeners = new Map();
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && waiting.has(msg.id)) {
      waiting.get(msg.id)(msg);
      waiting.delete(msg.id);
    } else if (msg.method) {
      listeners.get(msg.method)?.(msg.params);
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++seq;
      waiting.set(id, (msg) => (msg.error ? reject(new Error(`${method}: ${msg.error.message}`)) : resolve(msg.result)));
      ws.send(JSON.stringify({ id, method, params }));
    });
  async function evaluate(expression) {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(`${expression.slice(0, 80)}…: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
    return r.result.value;
  }
  async function waitFor(expression, ms = 30_000) {
    for (let t = 0; t < ms; t += 200) {
      // Only yes or no comes back: an element that React made cannot be sent over, and would look like a no
      if (await evaluate(`Promise.resolve(${expression}).then((v) => !!v)`).catch(() => false)) return;
      await sleep(200);
    }
    throw new Error(`Timed out waiting for ${expression}`);
  }
  const click = (finder, what) =>
    evaluate(`(() => { const el = ${finder}; if (!el) return false; el.click(); return true; })()`).then((ok) => {
      if (!ok) throw new Error(`Could not find ${what}`);
    });
  const close = () => {
    ws.close();
    app.kill();
  };

  await send('Page.enable');
  await send('Runtime.enable');
  // The page is listed before it has loaded; localStorage is off limits until then
  await waitFor(`document.readyState === 'complete' && location.protocol.startsWith('http') && document.querySelectorAll('[data-item], [aria-expanded]').length > 0`, 60_000);
  return { pid: app.pid, exited: () => exited, send, evaluate, waitFor, click, close, on: (event, f) => listeners.set(event, f) };
}
