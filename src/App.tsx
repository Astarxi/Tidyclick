import { getCurrentWindow } from '@tauri-apps/api/window';
import { AnimatePresence, MotionConfig, motion } from 'motion/react';
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { Icon } from './components/Icon';
import { TitleBar } from './components/TitleBar';
import { ToastHost } from './components/Toast';
import { HistoryView } from './features/history/HistoryView';
import { CustomDialog } from './features/main/CustomDialog';
import { Inspector } from './features/main/Inspector';
import { Island, useBarCover } from './features/main/Island';
import { ItemList } from './features/main/ItemList';
import { Preview } from './features/main/Preview';
import { Sidebar } from './features/main/Sidebar';
import { CommandPalette } from './features/palette/CommandPalette';
import { ConfirmDialog } from './features/settings/ConfirmDialog';
import { ElevationDialog } from './features/settings/ElevationDialog';
import { SettingsPopover } from './features/settings/SettingsPopover';
import { inTauri } from './lib/api';
import { useCompact } from './lib/hooks';
import { fade } from './lib/motion';
import { pendingCount, useStore } from './lib/store';
import { t, tr } from './lib/i18n';

/**
 * 换主题时整个窗口一起淡入新颜色。
 * 以前是直接换 data-theme：有的元素带 0.16 秒或 0.26 秒的颜色过渡，有的没有，于是一块一块地先后变色。
 * 现在用 View Transitions 给新旧两帧做交叉淡化，期间关掉所有元素自己的过渡；不支持或用户关了动画就直接换。
 */
function switchTheme(next: 'dark' | 'light') {
  const root = document.documentElement;
  if (root.dataset.theme === next) return;
  const swap = () => {
    root.classList.add('theme-swap');
    root.dataset.theme = next;
  };
  const done = () => root.classList.remove('theme-swap');
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (!document.startViewTransition || reduce) {
    swap();
    // 等新颜色画出来再把过渡还回去
    requestAnimationFrame(() => requestAnimationFrame(done));
    return;
  }
  document.startViewTransition(swap).finished.finally(done);
}

function useTheme() {
  const theme = useStore((s) => s.theme);
  useEffect(() => {
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const apply = () => {
      const dark = theme === 'dark' || (theme === 'system' && mq.matches);
      switchTheme(dark ? 'dark' : 'light');
      if (inTauri) getCurrentWindow().setTheme(theme === 'system' ? null : theme).catch(() => {});
    };
    apply();
    mq.addEventListener('change', apply);
    return () => mq.removeEventListener('change', apply);
  }, [theme]);
}

function useShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      const s = useStore.getState();
      const typing = !!(e.target as HTMLElement).closest?.('input, textarea');
      if (mod && key === 'k') {
        e.preventDefault();
        s.setPalette(!s.paletteOpen);
      } else if (mod && key === 'h') {
        e.preventDefault();
        s.setView(s.view === 'history' ? 'main' : 'history');
      } else if (mod && e.key === 'Enter') {
        e.preventDefault();
        void s.apply();
      } else if (mod && !typing && (key === 'z' || key === 'y')) {
        // 只撤还没应用的改动；应用过的在快照里撤销
        e.preventDefault();
        if (key === 'y' || e.shiftKey) s.redoPending();
        else s.undoPending();
      } else if (e.key === 'F5') {
        e.preventDefault();
        void s.rescan();
      } else if (import.meta.env.PROD && (e.key === 'F7' || (mod && ['r', 'p', 'f', 'g', 'u', 'j'].includes(key)))) {
        // 桌面应用里屏蔽浏览器自带的刷新、打印、查找等快捷键（Ctrl+F 由列表自己的筛选框接手）
        e.preventDefault();
      }
    };
    // 屏蔽 WebView 自带的右键菜单：界面里所有菜单都是自绘的
    const onContext = (e: MouseEvent) => {
      if (import.meta.env.PROD && !(e.target as HTMLElement).closest('input, textarea')) e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('contextmenu', onContext);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('contextmenu', onContext);
    };
  }, []);
}

/**
 * 还有没应用的改动时，关窗口先问一句。没有的时候不接管关闭：
 * 接管后要等页面回话才能关，万一页面卡住，窗口就关不掉了。
 */
function useCloseGuard() {
  const dirty = useStore((s) => pendingCount(s) > 0);
  useEffect(() => {
    if (!inTauri || !dirty) return;
    const w = getCurrentWindow();
    let un: (() => void) | undefined;
    let gone = false;
    void w
      .onCloseRequested((e) => {
        if (!useStore.getState().askBeforeClose(() => void w.destroy())) e.preventDefault();
      })
      .then((f) => (gone ? f() : (un = f)));
    return () => {
      gone = true;
      un?.();
    };
  }, [dirty]);
}

/** 切回窗口时，如果上次扫描是好几分钟前的，悄悄再扫一遍：期间可能刚装过、卸过软件 */
const STALE_MS = 5 * 60_000;
function useFreshOnFocus() {
  useEffect(() => {
    const onFocus = () => {
      const s = useStore.getState();
      if (s.status === 'ready' && s.scan && !s.refreshing && Date.now() - s.scan.scannedAt > STALE_MS) void s.rescan(true);
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, []);
}

export default function App() {
  const load = useStore((s) => s.load);
  const status = useStore((s) => s.status);
  const error = useStore((s) => s.error);
  const view = useStore((s) => s.view);

  useTheme();
  useShortcuts();
  useFreshOnFocus();
  useCloseGuard();

  useEffect(() => {
    void load();
    // 首帧画好再显示窗口，避免白屏闪一下
    if (inTauri) requestAnimationFrame(() => getCurrentWindow().show());
  }, [load]);

  return (
    <MotionConfig reducedMotion="user">
      <div className="flex h-full flex-col">
        <TitleBar />
        {status === 'error' ? (
          <ErrorState message={error?.message ? tr(error.message) : t('未知错误')} onRetry={load} />
        ) : (
          <div className="flex min-h-0 flex-1 gap-2 px-2 pb-2">
            <Sidebar />
            {/* 两页叠在一起交叉过渡，中间不留空白 */}
            <div className="relative min-w-0 flex-1">
              <AnimatePresence initial={false}>
                <motion.div
                  key={view}
                  className="absolute inset-0 flex gap-2"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1, transition: fade(0.2) }}
                  exit={{ opacity: 0, transition: fade(0.16), pointerEvents: 'none' }}
                >
                  {view === 'main' ? <MainView /> : <HistoryView />}
                </motion.div>
              </AnimatePresence>
            </div>
          </div>
        )}
      </div>
      <CommandPalette />
      <SettingsPopover />
      <ElevationDialog />
      <CustomDialog />
      <ConfirmDialog />
      <ToastHost />
    </MotionConfig>
  );
}

function MainView() {
  const compact = useCompact();
  /** 窗口太窄放不下预览时，详情卡片浮在列表上，改动条要让到它上面 */
  const [card, setCard] = useState(0);
  const sheet = useRef<HTMLDivElement>(null);
  const details = useStore((s) => s.details);
  // 选中的那一行被卡片盖住时，把它滚上来。列表下面也要多留卡片那么高，最后几行才滚得上来
  useEffect(() => {
    if (!compact || !card || !details) return;
    const row = sheet.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(details)}"]`);
    const box = row?.closest<HTMLElement>('[data-viewport]');
    if (!row || !box) return;
    const over = row.getBoundingClientRect().bottom - (box.getBoundingClientRect().bottom - card - 20);
    if (over > 0) box.scrollBy({ top: over, behavior: 'smooth' });
  }, [compact, card, details]);
  // 改动条升起来时，刚拨开关的那一行正好在它下面的话，也滚上来
  const cover = useBarCover();
  const under = useRef(0);
  under.current = compact ? card : 0;
  useEffect(() => {
    const row = cover ? document.activeElement?.closest<HTMLElement>('.row') : null;
    const box = row?.closest<HTMLElement>('[data-viewport]');
    if (!row || !box || !sheet.current?.contains(box)) return;
    const over = row.getBoundingClientRect().bottom - (box.getBoundingClientRect().bottom - under.current - cover - 8);
    if (over > 0) box.scrollBy({ top: over, behavior: 'smooth' });
  }, [cover]);
  return (
    <>
      <div ref={sheet} className="sheet relative flex min-w-0 flex-1 flex-col overflow-hidden" style={{ '--card': `${compact && card ? card + 28 : 0}px` } as CSSProperties}>
        <ItemList />
        {compact && <Inspector onHeight={setCard} />}
        <Island bottom={compact && card ? card + 20 : 16} />
      </div>
      {!compact && <Preview />}
    </>
  );
}

function ErrorState({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 text-center">
      <span className="flex h-11 w-11 items-center justify-center rounded-xl" style={{ background: 'var(--danger-soft)', color: 'var(--danger-soft-text)' }}>
        <Icon name="danger" size={20} />
      </span>
      <div className="font-medium">{t('没能读取右键菜单')}</div>
      <div className="max-w-[420px]" style={{ color: 'var(--sub)' }}>
        {message}
      </div>
      <button type="button" onClick={onRetry} className="btn-primary mt-2 h-8 rounded-full px-4">
        {t('重试')}
      </button>
    </div>
  );
}
