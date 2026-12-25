import { create } from 'zustand';
import { api, inTauri } from './api';
import { isAppError, type AppError, type ClassicUpdate, type CustomSpec, type MenuItem, type Page, type Scene, type ScanResult, type Snapshot, type State } from './types';
import { inPage } from './format';
import { due, fetchLatest, type Release } from './update';
import { getLangPref, saveLangPref, t, tr, type LangPref } from './i18n';

export type ThemePref = 'system' | 'dark' | 'light';
export type View = 'main' | 'history';

export interface Toast {
  id: number;
  text: string;
  tone: 'success' | 'info' | 'danger';
  action?: { label: string; run: () => void };
  /** 毫秒；0 表示不自动消失 */
  duration: number;
}

/** 需要用户点一下确认的操作，比如重启资源管理器、覆盖别处的修改 */
export interface Confirm {
  title: string;
  body: string;
  confirmLabel: string;
  tone: 'primary' | 'danger';
  run: () => void | Promise<void>;
  /** 不做这件事的按钮，默认写“稍后”或“取消” */
  cancelLabel?: string;
  /** 还有第三条路时放在最左边，比如“不应用，直接关闭” */
  other?: { label: string; run: () => void | Promise<void> };
}

/** 还没应用的改动 */
export interface Pending {
  pending: Record<string, boolean>;
  pendingClassic: boolean | null;
}

interface Store {
  status: 'loading' | 'ready' | 'error';
  error: AppError | null;
  scan: ScanResult | null;
  /** 正在后台重新扫描（界面上先显示着上次的结果） */
  refreshing: boolean;
  history: Snapshot[];

  view: View;
  /** 左边选中的那一页 */
  page: Page;
  /** 预览的是右键哪里。选中“全部软件”时，跟着正在看的菜单项走 */
  scene: Scene;
  /** 待应用的开关：itemId → 目标状态 */
  pending: Record<string, boolean>;
  /** 待应用的“Win11 默认显示经典菜单”，null 表示没改 */
  pendingClassic: boolean | null;
  /** 没应用的改动可以一步步撤销、重做（Ctrl+Z / Ctrl+Shift+Z） */
  past: Pending[];
  future: Pending[];
  applying: boolean;
  /** 刚应用完：底部的条上给一个“撤销” */
  applied: { n: number; snapshotId: string } | null;
  needElevation: boolean;
  /** 有改动要重启资源管理器才生效，但还没重启 */
  restartPending: boolean;
  restarting: boolean;
  confirm: Confirm | null;

  paletteOpen: boolean;
  settingsOpen: boolean;
  theme: ThemePref;
  autoRestart: boolean;
  /** 让主列表滚到某一项并闪一下 */
  focus: { itemId: string; nonce: number } | null;
  /** 快照页里选中的快照 */
  historySel: string | null;
  toast: Toast | null;
  /** 选中的菜单项：预览里标出来，旁边显示详情 */
  details: string | null;
  /** 鼠标指着的菜单项。列表和预览互相标出对方 */
  hover: string | null;
  /** 看过第一次打开时的说明了（见 Welcome） */
  welcomed: boolean;
  /** “添加菜单项”对话框，带着默认勾选的位置 */
  customDialog: { scenes: Scene[] } | null;
  /** 打开时检查新版本 */
  checkUpdates: boolean;
  /** 发现的新版本 */
  update: Release | null;

  load: () => Promise<void>;
  /** quiet：窗口回到前台时自己刷新，不弹提示 */
  rescan: (quiet?: boolean) => Promise<void>;
  setPage: (p: Page) => void;
  setView: (v: View) => void;
  toggle: (item: MenuItem) => void;
  setMany: (items: MenuItem[], enabled: boolean) => void;
  setPendingClassic: (v: boolean) => void;
  discard: () => void;
  undoPending: () => void;
  redoPending: () => void;
  apply: () => Promise<void>;
  /** 撤销刚才那次应用 */
  undoApplied: () => Promise<void>;
  dismissApplied: () => void;
  undoChange: (snapshotId: string, changeId: string, force?: boolean) => Promise<void>;
  restoreBefore: (snapshotId: string, force?: boolean) => Promise<number>;
  undoRestore: (snapshotId: string, force?: boolean) => Promise<void>;
  relaunchElevated: () => Promise<void>;
  /** 先看看有没有开着的文件夹窗口、正在复制的文件，有就先问用户 */
  requestRestart: () => Promise<void>;
  restartExplorer: () => Promise<void>;
  setConfirm: (c: Confirm | null) => void;
  setPalette: (open: boolean) => void;
  setSettings: (open: boolean) => void;
  setTheme: (t: ThemePref) => void;
  setAutoRestart: (v: boolean) => void;
  focusItem: (itemId: string) => void;
  selectSnapshot: (id: string) => void;
  showToast: (t: Omit<Toast, 'id' | 'duration' | 'tone'> & Partial<Pick<Toast, 'duration' | 'tone'>>) => void;
  hideToast: (id?: number) => void;
  setDetails: (itemId: string | null) => void;
  setHover: (itemId: string | null) => void;
  /** 收起第一次打开时的说明 */
  closeWelcome: () => void;
  /** 要关窗口了。没有待应用的改动时返回 true，直接关；有的话先问，用户选好了再调用 close */
  askBeforeClose: (close: () => void) => boolean;
  setCustomDialog: (v: { scenes: Scene[] } | null) => void;
  addCustom: (spec: CustomSpec) => Promise<boolean>;
  removeCustom: (item: MenuItem) => Promise<void>;
  setCheckUpdates: (v: boolean) => void;
  langPref: LangPref;
  /** 换界面语言：记下没应用的改动，重新加载页面 */
  setLang: (p: LangPref) => void;
  checkForUpdate: (force?: boolean) => Promise<void>;
}

const RESUME_KEY = 'tidyclick.resume';
const UPDATE_KEY = 'tidyclick.lastUpdateCheck';
/** 看过“第一次打开”的说明了 */
const WELCOMED_KEY = 'tidyclick.welcomed';
/** 告诉过用户“经典菜单又变回了新菜单” */
const LAPSED_KEY = 'tidyclick.lapsedTold';
/** 最多能往回撤几步 */
const PAST_LIMIT = 100;

/** 按 id 查菜单项。每次扫描结果建一次索引，避免到处 items.find */
const indexCache = new WeakMap<ScanResult, Map<string, MenuItem>>();
export function itemsById(scan: ScanResult | null): Map<string, MenuItem> {
  if (!scan) return new Map();
  let m = indexCache.get(scan);
  if (!m) indexCache.set(scan, (m = new Map(scan.items.map((i) => [i.id, i]))));
  return m;
}
let toastSeq = 0;
/** 正在进行的扫描。应用改动前要等它结束，免得按旧的结果去改 */
let scanning: Promise<unknown> | null = null;

/** 最近一次到的经典菜单。可能比扫描结果先到界面，扫描结果到了再补上 */
let lateClassic: ClassicUpdate | null = null;
function withClassic(scan: ScanResult): ScanResult {
  const u = lateClassic;
  if (!u || u.scannedAt !== scan.scannedAt) return scan;
  const byId = new Map(u.items.map((i) => [i.id, i]));
  return {
    ...scan,
    classicRows: u.classicRows,
    classicOff: u.classicOff,
    items: scan.items.map((i) => {
      const x = byId.get(i.id);
      return x ? { ...i, name: x.name, rawName: x.rawName, menuIcon: x.menuIcon, hiddenIn: x.hiddenIn, menuRows: x.menuRows, costMs: x.costMs } : i;
    }),
  };
}

function readPref<T extends string>(key: string, fallback: T): T {
  try {
    return (localStorage.getItem(key) as T) ?? fallback;
  } catch {
    return fallback;
  }
}

function savePref(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // 存不下就只这次有效
  }
}

/** 取出重新打开（或换语言）之前没应用的改动。只用一次，取完就删 */
function takeResume(): Pending | null {
  try {
    const raw = sessionStorage.getItem(RESUME_KEY) ?? localStorage.getItem(RESUME_KEY);
    if (!raw) return null;
    localStorage.removeItem(RESUME_KEY);
    sessionStorage.removeItem(RESUME_KEY);
    return JSON.parse(raw) as Pending;
  } catch {
    return null;
  }
}

export const useStore = create<Store>((set, get) => {
  /** 改“待应用”的开关，记下改之前的样子 */
  const change = (next: Partial<Pending>) => {
    const { pending, pendingClassic, past } = get();
    set({ ...next, past: [...past.slice(1 - PAST_LIMIT), { pending, pendingClassic }], future: [], applied: null });
  };
  /** 撤销、重做时，把存下的样子和现在的实际状态对一遍，去掉已经一致的 */
  const settle = (p: Pending): Pending => {
    const { scan } = get();
    const byId = itemsById(scan);
    return {
      pending: Object.fromEntries(Object.entries(p.pending).filter(([id, v]) => byId.has(id) && byId.get(id)!.enabled !== v)),
      pendingClassic: p.pendingClassic === scan?.classicMenu ? null : p.pendingClassic,
    };
  };
  const fail = (e: unknown) => {
    const err: AppError = isAppError(e) ? e : { code: 'other', message: String(e) };
    get().showToast({ text: tr(err.message), tone: 'danger', duration: 6000 });
    return err;
  };
  /** 应用过改动的人不用再看第一次打开时的说明 */
  const outgrow = (history: Snapshot[]) => {
    if (!get().welcomed && history.some((h) => h.kind === 'manual' || h.kind === 'restore')) get().closeWelcome();
  };
  const applyState = (s: State) => {
    outgrow(s.history);
    set({ scan: withClassic(s.scan), history: s.history, restartPending: s.restartPending });
    // 开了“自动重启”就接着重启；没开的话，底部会出现“需要重启资源管理器”的提示条
    if (s.restartPending && get().autoRestart) void get().requestRestart();
  };
  /** 撤销类操作出错：要提权的弹提权框；在别处被改过的，问用户要不要覆盖 */
  const failUndo = (e: unknown, retry: () => Promise<unknown>) => {
    if (isAppError(e) && e.code === 'needsElevation') set({ needElevation: true });
    else if (isAppError(e) && e.code === 'conflict')
      set({
        confirm: {
          title: t('这一项在别处被改过'),
          body: tr(e.message),
          confirmLabel: t('仍然撤销'),
          tone: 'danger',
          run: () => void retry(),
        },
      });
    else fail(e);
  };

  /** 扫描并取历史（历史放在扫描之后取，才包含扫描时新记下的快照），去掉已经和实际一致的待应用项 */
  const refresh = async () => {
    const scan = withClassic(await api.scan());
    const history = await api.history();
    outgrow(history);
    const byId = itemsById(scan);
    const { pending: old, pendingClassic } = get();
    const pending = Object.fromEntries(Object.entries(old).filter(([id, v]) => byId.has(id) && byId.get(id)!.enabled !== v));
    set({ scan, history, pending, pendingClassic: pendingClassic === scan.classicMenu ? null : pendingClassic, status: 'ready', refreshing: false });
    return scan;
  };
  /**
   * “全部软件”里拨了一项，而它不在预览的位置出现：预览换到它会出现的地方，不然看不出有什么变化。
   * 有一项就在这里出现时不换。
   */
  const follow = (items: MenuItem[]) => {
    const { page, scene } = get();
    if (page !== 'all' || !items.length || items.some((i) => inPage(i, scene))) return;
    set({ scene: items[0].scenes[0] });
  };
  const track = <T,>(p: Promise<T>) => {
    scanning = p;
    void p.catch(() => {}).finally(() => {
      if (scanning === p) scanning = null;
    });
    return p;
  };

  return {
    status: 'loading',
    error: null,
    scan: null,
    refreshing: false,
    history: [],
    view: 'main',
    page: 'file',
    scene: 'file',
    pending: {},
    pendingClassic: null,
    past: [],
    future: [],
    applying: false,
    applied: null,
    needElevation: false,
    restartPending: false,
    restarting: false,
    confirm: null,
    paletteOpen: false,
    settingsOpen: false,
    theme: readPref<ThemePref>('tidyclick.theme', 'system'),
    // 重启资源管理器会关掉打开的文件夹窗口，默认不自动重启，改完后提示用户
    autoRestart: readPref<string>('tidyclick.autoRestart', 'false') === 'true',
    focus: null,
    historySel: null,
    toast: null,
    details: null,
    hover: null,
    welcomed: readPref<string>(WELCOMED_KEY, '') === '1',
    customDialog: null,
    checkUpdates: readPref<string>('tidyclick.checkUpdates', 'true') !== 'false',
    langPref: getLangPref(),
    update: null,

    async load() {
      set({ status: 'loading', error: null });
      // 先显示上次的扫描结果，后台再重新扫描；有变化的行会用动画更新。第一次打开时没有上次的结果
      try {
        const cached = await api.cachedScan();
        if (cached) {
          set({ scan: cached, status: 'ready', refreshing: true });
          void api
            .history()
            .then((history) => get().refreshing && set({ history }))
            .catch(() => {});
        }
      } catch {
        // 读不出来就当没有
      }
      try {
        const scan = await track(refresh());
        // 上次的改动没写完，启动时已经处理好了，告诉用户一声
        if (scan.notice) get().showToast({ text: tr(scan.notice), tone: 'info', duration: 0 });
        // 以管理员身份重新打开后，接着上次没应用的改动
        const saved = takeResume();
        if (saved) {
          const ids = new Set(scan.items.map((i) => i.id));
          const pending = Object.fromEntries(Object.entries(saved.pending).filter(([id]) => ids.has(id)));
          set({ pending, pendingClassic: saved.pendingClassic });
          const n = Object.keys(pending).length + (saved.pendingClassic === null ? 0 : 1);
          if (n && !scan.notice) get().showToast({ text: t('已接着上次的 {n} 项改动，确认后点“应用”', { n }), tone: 'info' });
        }
        // 设成过默认显示经典菜单，Windows 更新后又变回了新菜单：说一次，设置里那个开关下面也写着
        if (!scan.classicLapsed) savePref(LAPSED_KEY, '');
        else if (!saved && !scan.notice && !readPref<string>(LAPSED_KEY, '')) {
          savePref(LAPSED_KEY, '1');
          get().showToast({ text: t('Windows 更新后，经典菜单又变回了新菜单'), tone: 'info', duration: 0, action: { label: t('改回经典菜单'), run: () => get().setPendingClassic(true) } });
        }
        // 打开后过一会儿再查新版本，不和扫描抢时间
        if (inTauri) setTimeout(() => void get().checkForUpdate(), 4000);
      } catch (e) {
        set({ status: 'error', refreshing: false, error: isAppError(e) ? e : { code: 'other', message: String(e) } });
      }
    },

    async rescan(quiet = false) {
      if (scanning || get().applying) return;
      set({ refreshing: true });
      try {
        const scan = await track(refresh());
        if (!quiet) get().showToast({ text: t('扫描完成，共 {n} 个菜单项', { n: scan.items.length }), tone: 'success' });
      } catch (e) {
        set({ refreshing: false });
        if (!quiet) fail(e);
      }
    },

    // focus 用过就要丢掉：留着的话，换到哪一页列表都会再滚过去找它，一进来就停在下面
    setPage: (page) => set({ page, view: 'main', focus: null, details: null, hover: null, ...(page === 'all' ? {} : { scene: page }) }),
    setView: (view) => set({ view, focus: null, settingsOpen: false }),

    toggle(item) {
      if (item.locked) return;
      const pending = { ...get().pending };
      const current = item.id in pending ? pending[item.id] : item.enabled;
      const next = !current;
      if (next === item.enabled) delete pending[item.id];
      else pending[item.id] = next;
      follow([item]);
      change({ pending });
    },

    setMany(items, enabled) {
      const pending = { ...get().pending };
      for (const it of items) {
        if (it.locked) continue;
        if (it.enabled === enabled) delete pending[it.id];
        else pending[it.id] = enabled;
      }
      follow(items);
      change({ pending });
    },

    setPendingClassic(v) {
      const base = get().scan?.classicMenu ?? false;
      change({ pendingClassic: v === base ? null : v });
    },

    discard() {
      if (pendingCount(get()) > 0) change({ pending: {}, pendingClassic: null });
    },

    undoPending() {
      const { past, future, pending, pendingClassic, applying } = get();
      const last = past.at(-1);
      if (!last || applying) return;
      set({ ...settle(last), past: past.slice(0, -1), future: [...future, { pending, pendingClassic }] });
    },

    redoPending() {
      const { past, future, pending, pendingClassic, applying } = get();
      const next = future.at(-1);
      if (!next || applying) return;
      set({ ...settle(next), future: future.slice(0, -1), past: [...past, { pending, pendingClassic }] });
    },

    async apply() {
      if (get().applying) return;
      // 打开时先显示的是上次的结果：等这次扫描完，按最新的状态应用
      if (scanning) {
        set({ applying: true });
        try {
          await scanning;
        } catch {
          // 扫描失败会显示错误页，这里不用再提示
        }
        set({ applying: false });
      }
      const { pending, pendingClassic, scan } = get();
      if (!scan || get().status !== 'ready') return;
      const changes = Object.entries(pending).map(([itemId, enabled]) => ({ itemId, enabled }));
      if (!changes.length && pendingClassic === null) return;
      const byId = itemsById(scan);
      const needsAdmin = changes.some((c) => byId.get(c.itemId)?.needsAdmin);
      if (needsAdmin && !scan.elevated) {
        set({ needElevation: true });
        return;
      }
      set({ applying: true });
      try {
        // 不让后端直接重启：先问过用户（见 requestRestart）
        const res = await api.apply({ changes, classicMenu: pendingClassic, restartExplorer: false });
        const n = changes.length + (pendingClassic === null ? 0 : 1);
        set({ pending: {}, pendingClassic: null, past: [], future: [], applying: false, applied: { n, snapshotId: res.snapshotId } });
        applyState(res);
      } catch (e) {
        set({ applying: false });
        if (isAppError(e) && e.code === 'needsElevation') set({ needElevation: true });
        else fail(e);
      }
    },

    async undoApplied() {
      const { applied } = get();
      if (!applied) return;
      set({ applied: null });
      const { history } = get();
      if (history[0]?.id === applied.snapshotId) {
        await get().restoreBefore(applied.snapshotId);
        return;
      }
      // 应用完重新扫描时又发现了软件新加的项，那张快照排在前面：只撤这一次的改动，不碰新来的
      for (const c of history.find((h) => h.id === applied.snapshotId)?.changes ?? []) if (!c.undone) await get().undoChange(applied.snapshotId, c.id);
    },
    dismissApplied: () => set({ applied: null }),

    async undoChange(snapshotId, changeId, force = false) {
      try {
        const res = await api.undoChange(snapshotId, changeId, force);
        // 单独撤过以后，改动条上“已应用 N 项”就不对了
        set({ applied: null });
        applyState(res);
      } catch (e) {
        failUndo(e, () => get().undoChange(snapshotId, changeId, true));
      }
    },

    async restoreBefore(snapshotId, force = false) {
      try {
        const res = await api.restoreBefore(snapshotId, force);
        set({ applied: null });
        applyState(res);
        if (res.count > 0) {
          get().showToast({
            text: t('已还原 {n} 项，当前状态已存为新快照', { n: res.count }),
            tone: 'success',
            duration: 5200,
            action: { label: t('撤销'), run: () => void get().undoRestore(res.snapshotId) },
          });
        } else get().showToast({ text: t('没有需要还原的改动'), tone: 'info' });
        return res.count;
      } catch (e) {
        failUndo(e, () => get().restoreBefore(snapshotId, true));
        return 0;
      }
    },

    async undoRestore(snapshotId, force = false) {
      try {
        applyState(await api.undoRestore(snapshotId, force));
        get().showToast({ text: t('已撤销这次还原'), tone: 'info' });
      } catch (e) {
        failUndo(e, () => get().undoRestore(snapshotId, true));
      }
    },

    async relaunchElevated() {
      const { pending, pendingClassic } = get();
      localStorage.setItem(RESUME_KEY, JSON.stringify({ pending, pendingClassic }));
      try {
        await api.relaunchElevated();
      } catch (e) {
        localStorage.removeItem(RESUME_KEY);
        set({ needElevation: false });
        fail(e);
      }
    },

    async requestRestart() {
      if (get().restarting || get().confirm) return;
      let status = { windows: 0, busy: false };
      try {
        status = await api.explorerStatus();
      } catch {
        // 看不了就当没有，下面照样会问一句
      }
      if (!status.busy && status.windows === 0) {
        await get().restartExplorer();
        return;
      }
      const what = [
        status.busy ? t('有文件正在复制或移动，重启会把它打断') : '',
        status.windows > 0 ? t('打开着的 {n} 个文件夹窗口会被关掉', { n: status.windows }) : '',
      ].filter(Boolean);
      set({
        confirm: {
          title: t('现在重启资源管理器？'),
          body: `${what.join(t('；'))}${t('。任务栏和桌面会消失几秒再回来，电脑不会重启。')}`,
          confirmLabel: t('重启资源管理器'),
          tone: status.busy ? 'danger' : 'primary',
          run: () => get().restartExplorer(),
        },
      });
    },

    async restartExplorer() {
      if (get().restarting) return;
      set({ restarting: true });
      try {
        await api.restartExplorer();
        set({ restarting: false, restartPending: false, applied: null });
        get().showToast({ text: t('资源管理器已重启，改动已经生效'), tone: 'success' });
      } catch (e) {
        set({ restarting: false });
        fail(e);
      }
    },

    setConfirm: (confirm) => set({ confirm }),

    setPalette: (paletteOpen) => set({ paletteOpen, settingsOpen: false }),
    setSettings: (settingsOpen) => set({ settingsOpen }),
    setTheme(theme) {
      savePref('tidyclick.theme', theme);
      set({ theme });
    },
    setAutoRestart(autoRestart) {
      savePref('tidyclick.autoRestart', String(autoRestart));
      set({ autoRestart });
    },
    focusItem(itemId) {
      const item = itemsById(get().scan).get(itemId);
      if (!item) return;
      const { page, scene } = get();
      // 这一页就有它就不换页；没有的话换到它出现的第一个位置
      const next = inPage(item, scene) ? scene : item.scenes[0];
      set({ view: 'main', page: page === 'all' ? 'all' : next, scene: next, details: itemId, focus: { itemId, nonce: Date.now() } });
    },
    selectSnapshot: (historySel) => set({ historySel }),

    showToast(t) {
      const id = ++toastSeq;
      set({ toast: { id, tone: 'success', duration: 4200, ...t } });
    },
    hideToast(id) {
      if (id === undefined || get().toast?.id === id) set({ toast: null });
    },

    setDetails(details) {
      const item = details ? itemsById(get().scan).get(details) : undefined;
      const { page, scene } = get();
      // “全部软件”里选中一项时，预览换到它会出现的位置
      if (item && page === 'all' && !inPage(item, scene)) set({ details, scene: item.scenes[0] });
      else set({ details });
    },
    setHover: (hover) => {
      if (get().hover !== hover) set({ hover });
    },
    closeWelcome() {
      savePref(WELCOMED_KEY, '1');
      set({ welcomed: true });
    },

    askBeforeClose(close) {
      const { scan, pending, pendingClassic } = get();
      const n = pendingCount(get());
      if (!n) return true;
      const byId = itemsById(scan);
      const restart = pendingClassic !== null || Object.keys(pending).some((id) => byId.get(id)?.needsRestart);
      set({
        paletteOpen: false,
        settingsOpen: false,
        confirm: {
          title: t('还有 {n} 项改动没应用', { n }),
          body: restart ? t('直接关闭就不会生效。有的改动要重启资源管理器才看得到，所以应用后窗口会先留着。') : t('直接关闭就不会生效。'),
          confirmLabel: restart ? t('应用') : t('应用并关闭'),
          cancelLabel: t('取消'),
          tone: 'primary',
          other: { label: t('不应用，直接关闭'), run: close },
          run: async () => {
            await get().apply();
            // 没应用成（要管理员权限、出错）或者还要重启资源管理器时，窗口留着让用户看到
            if (!pendingCount(get()) && !get().restartPending) close();
          },
        },
      });
      return false;
    },
    setCustomDialog: (customDialog) => set({ customDialog }),

    async addCustom(spec) {
      try {
        const before = itemsById(get().scan);
        const res = await api.addCustom(spec);
        applyState(res);
        set({ customDialog: null });
        // 刚加的那一项：滚过去闪一下
        const added = res.scan.items.find((i) => i.custom && !before.has(i.id));
        get().showToast({
          text: t('已添加「{name}」，右键菜单里马上就能看到', { name: spec.name.trim() }),
          tone: 'success',
          action: { label: t('撤销'), run: () => void get().undoChange(res.snapshotId, res.history.find((s) => s.id === res.snapshotId)?.changes[0]?.id ?? '') },
        });
        if (added) get().focusItem(added.id);
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    },

    async removeCustom(item) {
      try {
        const res = await api.removeCustom(item.id);
        applyState(res);
        const { pending } = get();
        if (item.id in pending) {
          const rest = { ...pending };
          delete rest[item.id];
          set({ pending: rest });
        }
        set({ details: null });
        get().showToast({
          text: t('已删除「{name}」', { name: item.name }),
          tone: 'success',
          action: { label: t('撤销'), run: () => void get().undoChange(res.snapshotId, res.history.find((s) => s.id === res.snapshotId)?.changes[0]?.id ?? '') },
        });
      } catch (e) {
        fail(e);
      }
    },

    setLang(p) {
      if (p === get().langPref) return;
      saveLangPref(p);
      const { pending, pendingClassic } = get();
      if (Object.keys(pending).length || pendingClassic !== null) sessionStorage.setItem(RESUME_KEY, JSON.stringify({ pending, pendingClassic }));
      set({ langPref: p });
      location.reload();
    },

    setCheckUpdates(checkUpdates) {
      savePref('tidyclick.checkUpdates', String(checkUpdates));
      set({ checkUpdates });
      if (checkUpdates) void get().checkForUpdate(true);
      else set({ update: null });
    },

    async checkForUpdate(force = false) {
      if (!get().checkUpdates) return;
      const last = Number(localStorage.getItem(UPDATE_KEY)) || null;
      if (!force && !due(last)) return;
      const release = await fetchLatest(__APP_VERSION__);
      localStorage.setItem(UPDATE_KEY, String(Date.now()));
      if (!release || !get().checkUpdates) return;
      set({ update: release });
      get().showToast({
        text: t('Tidyclick {version} 已发布', { version: release.version }),
        tone: 'info',
        duration: 0,
        action: { label: t('去下载'), run: () => void api.openUrl(release.url).catch(fail) },
      });
    },
  };
});

api.onClassic((u) => {
  lateClassic = u;
  const { scan } = useStore.getState();
  if (scan) useStore.setState({ scan: withClassic(scan) });
});

/** 某一项当前在界面上显示的状态（含未应用的改动） */
export function effectiveEnabled(item: MenuItem, pending: Record<string, boolean>) {
  return item.id in pending ? pending[item.id] : item.enabled;
}

export function pendingCount(s: Pick<Store, 'pending' | 'pendingClassic'>) {
  return Object.keys(s.pending).length + (s.pendingClassic === null ? 0 : 1);
}
