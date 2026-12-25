import { animate, AnimatePresence, motion, useMotionValue } from 'motion/react';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Counter } from '../../components/Counter';
import { Icon } from '../../components/Icon';
import { ScrollArea } from '../../components/ScrollArea';
import { Spinner } from '../../components/Spinner';
import { ItemGlyph } from '../../components/Tiles';
import { away, fade, glide, pose, spring } from '../../lib/motion';
import { itemsById, pendingCount, useStore } from '../../lib/store';
import type { MenuItem } from '../../lib/types';
import { t } from '../../lib/i18n';

/** 应用完，“已应用”停留多久 */
const DONE_MS = 6000;
/** 展开的改动清单最多多高，再多就在里面滚动 */
const MAX_LIST = 264;

type Mode = 'pending' | 'applying' | 'restart' | 'restarting' | 'done';

type State = ReturnType<typeof useStore.getState>;
/** 改动条现在该显示什么，不用显示时为 null */
function modeOf(s: Pick<State, 'pending' | 'pendingClassic' | 'applying' | 'applied' | 'restartPending' | 'restarting'>, onlyRestart: boolean): Mode | null {
  const own: Mode | null = s.applying ? 'applying' : pendingCount(s) > 0 ? 'pending' : null;
  return (!onlyRestart && own) || (s.restarting ? 'restarting' : s.restartPending ? 'restart' : s.applied && !onlyRestart ? 'done' : null);
}

/** 改动条盖住列表底部多高：没有它时为 0。列表自己在底下留的 20px 不算在里面 */
export const useBarCover = (onlyRestart = false) => useStore((s) => (modeOf(s, onlyRestart) ? 64 : 0));

/**
 * 浮在列表下面的改动条：拨了开关就升起来，应用、重启、撤销都在这一个地方接着做。
 * 几种状态共用一块底，宽和高用弹簧变过去，不会一条收起、另一条再冒出来。
 * 快照页也有它，只管重启（onlyRestart）：在那里撤销了改动，提醒还在老地方，不用再弹一条通知。
 */
export function Island({ bottom = 16, onlyRestart = false }: { bottom?: number; onlyRestart?: boolean }) {
  const pending = useStore((s) => s.pending);
  const pendingClassic = useStore((s) => s.pendingClassic);
  const scan = useStore((s) => s.scan);
  const applied = useStore((s) => s.applied);
  const mode = useStore((s) => modeOf(s, onlyRestart));
  const dismissApplied = useStore((s) => s.dismissApplied);

  const n = pendingCount({ pending, pendingClassic });
  const items = useMemo(() => {
    const byId = itemsById(scan);
    return Object.keys(pending)
      .map((id) => byId.get(id))
      .filter((i): i is MenuItem => !!i)
      .reverse();
  }, [scan, pending]);

  useEffect(() => {
    if (mode !== 'done') return;
    const timer = window.setTimeout(dismissApplied, DONE_MS);
    return () => window.clearTimeout(timer);
  }, [mode, applied, dismissApplied]);

  return (
    <motion.div className="@container pointer-events-none absolute inset-x-3 bottom-0 z-30 flex justify-center" initial={false} animate={{ transform: pose(-bottom) }} transition={glide(spring.page)}>
      {/* 换页时它已经在了，跟着页面一起淡入，不再升一次 */}
      <AnimatePresence initial={false}>
        {mode && (
          <motion.div
            key="island"
            initial={{ transform: away(28, 0.92), opacity: 0 }}
            animate={{ transform: pose(0), opacity: 1, transition: { ...spring.pop, opacity: fade(0.2) } }}
            exit={{ transform: away(24, 0.94), opacity: 0, transition: { duration: 0.2, ease: [0.4, 0, 1, 1] } }}
          >
            <Shell mode={mode}>
              {mode === 'pending' && <PendingBody n={n} items={items} pending={pending} classic={pendingClassic} />}
              {mode === 'applying' && <Line icon={<Spinner />} text={t('正在应用')} />}
              {mode === 'restarting' && <Line icon={<Spinner />} text={t('正在重启资源管理器…')} />}
              {mode === 'restart' && <RestartBody n={onlyRestart ? 0 : (applied?.n ?? 0)} />}
              {mode === 'done' && applied && <DoneBody n={applied.n} snapshotId={applied.snapshotId} />}
            </Shell>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.div>
  );
}

/** 那块底：量出内容的大小，用弹簧变过去；内容交叉淡化 */
function Shell({ mode, children }: { mode: Mode; children: ReactNode }) {
  const width = useMotionValue(0);
  const height = useMotionValue(0);
  const ro = useRef<ResizeObserver | null>(null);
  const measure = useCallback(
    (el: HTMLDivElement | null) => {
      if (!el) return;
      ro.current?.disconnect();
      const read = () => {
        // 刚出现时直接到位，之后才用弹簧
        if (!width.get()) {
          width.set(el.offsetWidth);
          height.set(el.offsetHeight);
          return;
        }
        animate(width, el.offsetWidth, spring.move);
        animate(height, el.offsetHeight, spring.height);
      };
      read();
      ro.current = new ResizeObserver(read);
      ro.current.observe(el);
    },
    [width, height],
  );
  useEffect(() => () => ro.current?.disconnect(), []);

  return (
    <motion.div role="status" className="island pointer-events-auto relative overflow-hidden rounded-[22px]" style={{ width, height }}>
      <AnimatePresence initial={false}>
        <motion.div
          key={mode}
          ref={measure}
          className="absolute bottom-0 left-1/2 w-max max-w-[100cqw] -translate-x-1/2"
          initial={{ opacity: 0, transform: away(6) }}
          animate={{ opacity: 1, transform: pose(0), transition: fade(0.26, 0.05) }}
          exit={{ opacity: 0, transform: away(-6), transition: fade(0.12) }}
        >
          {children}
        </motion.div>
      </AnimatePresence>
    </motion.div>
  );
}

function Line({ icon, text, sub, children }: { icon?: ReactNode; text: ReactNode; sub?: ReactNode; children?: ReactNode }) {
  return (
    <div className={`flex flex-wrap items-center gap-2 pl-4 ${sub ? 'min-h-14 py-2 pr-3' : `min-h-11 py-1.5 ${children ? 'pr-1.5' : 'pr-5'}`}`}>
      {icon}
      <span className="mr-2 flex min-w-0 flex-col whitespace-nowrap">
        <span className="truncate">{text}</span>
        {sub && (
          <span className="mt-px truncate text-[12px]" style={{ color: 'var(--island-sub)' }}>
            {sub}
          </span>
        )}
      </span>
      {/* 窗口窄、一行放不下时，按钮整组换到下一行 */}
      {children && <span className="ml-auto flex items-center gap-2">{children}</span>}
    </div>
  );
}

function Btn({ onClick, children, primary }: { onClick: () => void; children: ReactNode; primary?: boolean }) {
  return (
    <button type="button" onClick={onClick} className={`${primary ? 'island-primary px-4' : 'island-btn px-3'} flex h-8 flex-none items-center rounded-full whitespace-nowrap`}>
      {children}
    </button>
  );
}

function PendingBody({ n, items, pending, classic }: { n: number; items: MenuItem[]; pending: Record<string, boolean>; classic: boolean | null }) {
  const [open, setOpen] = useState(false);
  const discard = useStore((s) => s.discard);
  const apply = useStore((s) => s.apply);
  const autoRestart = useStore((s) => s.autoRestart);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      setOpen(false);
    };
    const onDown = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('pointerdown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('pointerdown', onDown);
    };
  }, [open]);

  const restart = classic !== null || items.some((i) => i.needsRestart);
  const note = !restart ? t('应用后会自动拍快照，立即生效') : autoRestart ? t('应用后会自动拍快照，并重启资源管理器') : t('应用后会自动拍快照，重启资源管理器后生效');

  return (
    <div ref={box} className="w-[348px]">
      {/* 收起时清单先不占地方、原地淡掉，那块底的高度同时滑下来 */}
      <AnimatePresence initial={false} mode="popLayout" anchorY="bottom">
        {open && (
          <motion.div key="list" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.24, 0.06) }} exit={{ opacity: 0, transition: fade(0.14) }}>
            <div style={{ height: Math.min(MAX_LIST, n * 36 + 12) }}>
              <ScrollArea className="h-full [--bar-top:16px]" viewportClassName="px-2 pt-2 pb-1">
                {classic !== null && (
                  <Change
                    icon={<Icon name="showMore" size={16} />}
                    name={t('Win11 默认显示经典菜单')}
                    on={classic}
                    onRevert={() => {
                      const s = useStore.getState();
                      s.setPendingClassic(s.scan?.classicMenu ?? false);
                    }}
                  />
                )}
                {items.map((i) => (
                  <Change key={i.id} icon={<ItemGlyph item={i} size={18} />} name={i.name} on={pending[i.id]} onRevert={() => useStore.getState().toggle(i)} />
                ))}
              </ScrollArea>
            </div>
            <div className="mx-4 pt-1.5 pb-2.5 text-[12px]" style={{ color: 'var(--island-sub)' }}>
              {note}
            </div>
            <div className="mx-4 h-px" style={{ background: 'var(--island-line)' }} />
          </motion.div>
        )}
      </AnimatePresence>
      <div className="flex h-11 items-center gap-1 pr-1.5 pl-1.5">
        <button type="button" aria-expanded={open} aria-label={t('看看改了哪些')} onClick={() => setOpen(!open)} className="island-btn flex h-8 min-w-0 flex-1 items-center gap-2 rounded-full pr-2.5 pl-2.5">
          <Glyphs items={items} classic={classic !== null} />
          <span className="flex min-w-0 items-center gap-1 truncate">
            <Counter value={n} className="font-semibold" />
            <span className="truncate">{t('项改动', { n })}</span>
          </span>
          <Icon name="chevron" size={13} strokeWidth={2.2} style={{ color: 'var(--island-sub)', transform: `rotate(${open ? 90 : -90}deg)`, transition: 'transform .48s var(--spring-height)' }} />
        </button>
        <Btn onClick={discard}>{t('放弃')}</Btn>
        <Btn primary onClick={() => void apply()}>
          {t('应用')}
        </Btn>
      </div>
    </div>
  );
}

/** 改动条最左边叠着的几个图标：最近动过的三项 */
function Glyphs({ items, classic }: { items: MenuItem[]; classic: boolean }) {
  const top = items.slice(0, 3);
  return (
    <span className="flex flex-none items-center" aria-hidden="true">
      <AnimatePresence initial={false} mode="popLayout">
        {top.map((i, k) => (
          <motion.span
            key={i.id}
            layout
            className="flex h-5 w-5 items-center justify-center overflow-hidden rounded-full"
            style={{ background: 'var(--island-chip)', boxShadow: '0 0 0 2px var(--island)', marginLeft: k ? -6 : 0, zIndex: 3 - k }}
            initial={{ scale: 0, opacity: 0 }}
            animate={{ scale: 1, opacity: 1 }}
            exit={{ scale: 0, opacity: 0 }}
            transition={spring.move}
          >
            <ItemGlyph item={i} size={14} />
          </motion.span>
        ))}
      </AnimatePresence>
      {!top.length && classic && <Icon name="showMore" size={16} />}
    </span>
  );
}

function Change({ icon, name, on, onRevert }: { icon: ReactNode; name: string; on: boolean; onRevert: () => void }) {
  return (
    <div className="island-row flex h-9 items-center gap-2.5 rounded-[10px] pr-1 pl-2.5">
      <span className="flex w-[18px] flex-none justify-center">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{name}</span>
      <span className="flex-none text-[12px]" style={{ color: on ? 'var(--island-on)' : 'var(--island-sub)' }}>
        {on ? t('开启#tag') : t('关闭#tag')}
      </span>
      <button type="button" aria-label={t('撤回「{name}」的改动', { name })} onClick={onRevert} className="island-btn flex h-7 w-7 flex-none items-center justify-center rounded-full">
        <Icon name="undo" size={14} strokeWidth={2} />
      </button>
    </div>
  );
}

const Tick = () => (
  <motion.span className="flex" style={{ color: 'var(--island-on)' }} initial={{ transform: away(0, 0.4) }} animate={{ transform: pose(0) }} transition={spring.knob}>
    <Icon name="success" size={16} strokeWidth={2} />
  </motion.span>
);

function DoneBody({ n, snapshotId }: { n: number; snapshotId: string }) {
  const undoApplied = useStore((s) => s.undoApplied);
  const look = () => {
    const s = useStore.getState();
    s.selectSnapshot(snapshotId);
    s.dismissApplied();
    s.setView('history');
  };
  return (
    <Line icon={<Tick />} text={t('已应用 {n} 项', { n })}>
      <Btn onClick={look}>{t('看快照')}</Btn>
      <Btn primary onClick={() => void undoApplied()}>
        {t('撤销')}
      </Btn>
    </Line>
  );
}

function RestartBody({ n }: { n: number }) {
  const undoApplied = useStore((s) => s.undoApplied);
  const requestRestart = useStore((s) => s.requestRestart);
  return (
    <Line
      icon={n > 0 ? <Tick /> : <Icon name="refresh" size={15} strokeWidth={2} />}
      text={n > 0 ? t('已应用 {n} 项，重启资源管理器后生效', { n }) : t('改动要重启资源管理器后才生效')}
      sub={t('任务栏会消失几秒，电脑不会重启')}
    >
      {n > 0 && <Btn onClick={() => void undoApplied()}>{t('撤销')}</Btn>}
      <Btn onClick={() => useStore.setState({ restartPending: false, applied: null })}>{t('稍后')}</Btn>
      <Btn primary onClick={() => void requestRestart()}>
        {t('重启资源管理器#bar')}
      </Btn>
    </Line>
  );
}
