import { beforeAll, describe, expect, it, vi } from 'vitest';

// 测试跑在 Node 里，没有浏览器的存储，给一个内存版
function memoryStorage(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    clear: () => m.clear(),
    getItem: (k) => m.get(k) ?? null,
    key: (i) => [...m.keys()][i] ?? null,
    removeItem: (k) => void m.delete(k),
    setItem: (k, v) => void m.set(k, String(v)),
  };
}
vi.stubGlobal('localStorage', memoryStorage());
vi.stubGlobal('sessionStorage', memoryStorage());

const { itemsById, pendingCount, useStore } = await import('./store');
const s = () => useStore.getState();
const byId = (id: string) => s().scan!.items.find((i) => i.id === id)!;

describe('store (with the mock backend)', () => {
  beforeAll(async () => {
    await s().load();
    expect(s().status).toBe('ready');
  });

  it('keeps only real differences as pending', () => {
    const zip = byId('zip');
    s().toggle(zip);
    expect(s().pending).toEqual({ zip: false });
    s().toggle(zip);
    expect(s().pending).toEqual({});

    s().setMany([byId('gitbash'), byId('zip')], false);
    expect(s().pending).toEqual({ zip: false });
    s().setPendingClassic(!s().scan!.classicMenu);
    expect(pendingCount(s())).toBe(2);
    s().discard();
    expect(pendingCount(s())).toBe(0);
  });

  it('steps back and forward through changes that are not applied yet', () => {
    const start = s().past.length;
    s().toggle(byId('zip'));
    s().setPendingClassic(true);
    s().undoPending();
    expect(s().pendingClassic).toBeNull();
    expect(s().pending).toEqual({ zip: false });
    s().undoPending();
    expect(pendingCount(s())).toBe(0);
    s().redoPending();
    s().redoPending();
    expect(s().pending).toEqual({ zip: false });
    expect(s().pendingClassic).toBe(true);
    // A discard is a step like any other: it can be taken back
    s().discard();
    s().undoPending();
    expect(pendingCount(s())).toBe(2);
    // A new change drops the redo steps
    s().toggle(byId('zip'));
    s().redoPending();
    expect(s().pending).toEqual({});
    while (s().past.length > start) s().undoPending();
    expect(pendingCount(s())).toBe(0);
  });

  it('follows the selected item with the preview on pages that cover every place', () => {
    s().setPage('folder');
    expect(s().scene).toBe('folder');
    s().setPage('all');
    expect(s().scene).toBe('folder');
    s().setDetails('sendto:docs');
    expect(s().scene).toBe('sendTo');
    // Shown from elsewhere: stays on the page, since it lists the item too
    s().focusItem('nv');
    expect([s().page, s().scene, s().details]).toEqual(['all', 'background', 'nv']);
    s().setPage('file');
    expect(s().details).toBeNull();
    // Not on this page: goes to the first place it shows in
    s().focusItem('nv');
    expect(s().page).toBe('background');
    s().setPage('file');
  });

  it('scrolls to an entry once, not again on every page opened after it', () => {
    s().setPage('background');
    s().focusItem('nv');
    expect(s().focus?.itemId).toBe('nv');
    s().setPage('file');
    expect(s().focus).toBeNull();
    s().focusItem('zip');
    s().setView('history');
    expect(s().focus).toBeNull();
    s().setView('main');
  });

  it('indexes items once per scan', () => {
    const scan = s().scan!;
    expect(itemsById(scan)).toBe(itemsById(scan));
    expect(itemsById(scan).get('zip')?.name).toBe('7-Zip');
    expect(itemsById(null).size).toBe(0);
  });

  it('applies pending changes, records a snapshot and waits for the user before restarting Explorer', async () => {
    s().toggle(byId('zip'));
    const before = s().history.length;
    await s().apply();
    expect(s().pending).toEqual({});
    expect(byId('zip').enabled).toBe(false);
    expect(s().history.length).toBe(before + 1);
    expect(s().restartPending).toBe(true);
    expect(s().restarting).toBe(false);
  });

  it('undoes the last apply from the bar', async () => {
    s().setMany([byId('code'), byId('yun')], false);
    await s().apply();
    expect(s().applied?.n).toBe(2);
    expect(byId('code').enabled).toBe(false);
    await s().undoApplied();
    expect(s().applied).toBeNull();
    expect(byId('code').enabled).toBe(true);
    expect(byId('yun').enabled).toBe(true);
  });

  it('leaves the restart reminder to the bar when a change is undone in Snapshots', async () => {
    s().hideToast(s().toast?.id ?? 0);
    s().setMany([byId('code'), byId('yun')], false);
    await s().apply();
    s().setView('history');
    const snap = s().history[0];
    await s().undoChange(snap.id, snap.changes[0].id);
    expect(s().restartPending).toBe(true);
    expect(s().toast).toBeNull();
    // “2 applied” would be wrong now
    expect(s().applied).toBeNull();
    await s().undoChange(snap.id, snap.changes[1].id);
    s().setView('main');
  });

  it('asks before undoing a change that was edited elsewhere, then forces it', async () => {
    await s().undoChange('s3', 'b3');
    const confirm = s().confirm;
    expect(confirm?.tone).toBe('danger');
    expect(confirm?.body).toContain('什么正在使用此文件？');
    s().setConfirm(null);
    await s().undoChange('s3', 'b3', true);
    expect(s().history.find((h) => h.id === 's3')!.changes.find((c) => c.id === 'b3')!.undone).toBe(true);
  });

  it('adds a custom item, removes it, and undoes the removal from history', async () => {
    const count = s().scan!.items.length;
    expect(await s().addCustom({ name: '用 Code 打开', program: 'C:\\Code.exe', scenes: ['file', 'folder'] })).toBe(true);
    const added = s().scan!.items.find((i) => i.custom)!;
    expect(added.scenes).toEqual(['file', 'folder']);
    expect(s().scan!.items.length).toBe(count + 1);
    expect(s().history[0].changes[0].action).toBe('created');

    s().setDetails(added.id);
    await s().removeCustom(added);
    expect(s().details).toBeNull();
    expect(s().scan!.items.length).toBe(count);
    const snap = s().history[0];
    expect(snap.changes[0].action).toBe('removed');
    await s().undoChange(snap.id, snap.changes[0].id);
    expect(s().scan!.items.some((i) => i.id === added.id)).toBe(true);
  });

  it('asks before closing only while something is waiting', async () => {
    s().discard();
    const close = vi.fn();
    expect(s().askBeforeClose(close)).toBe(true);
    expect(s().confirm).toBeNull();

    s().toggle(byId('zip'));
    const on = byId('zip').enabled;
    expect(s().askBeforeClose(close)).toBe(false);
    expect(close).not.toHaveBeenCalled();
    await s().confirm!.other!.run();
    expect(close).toHaveBeenCalledTimes(1);
    expect(byId('zip').enabled).toBe(on);

    // Applying stays open when File Explorer still has to restart, and closes otherwise
    await s().confirm!.run();
    expect(byId('zip').enabled).toBe(!on);
    expect(close).toHaveBeenCalledTimes(s().restartPending ? 1 : 2);
    s().setConfirm(null);
  });

  it('moves the preview to where a switched item appears', () => {
    s().setPage('all');
    useStore.setState({ scene: 'file' });
    s().toggle(byId('nv'));
    expect(s().scene).toBe('background');
    s().discard();
    s().setPage('file');
  });

  it('refuses to add an item without a place to show it', async () => {
    const count = s().scan!.items.length;
    expect(await s().addCustom({ name: 'X', program: 'C:\\x.exe', scenes: [] })).toBe(false);
    expect(s().scan!.items.length).toBe(count);
  });
});
