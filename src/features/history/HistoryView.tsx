import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useMemo, useRef, useState, type Ref } from 'react';
import { Icon } from '../../components/Icon';
import { ScrollArea } from '../../components/ScrollArea';
import { Spinner } from '../../components/Spinner';
import { Thumb, useSlide, type Slide } from '../../components/Thumb';
import { ItemGlyph } from '../../components/Tiles';
import { clock, dayText } from '../../lib/format';
import type { IconName } from '../../lib/icons';
import { useCompact } from '../../lib/hooks';
import { fade, spring } from '../../lib/motion';
import { itemsById, useStore } from '../../lib/store';
import type { ChangeAction, ChangeRecord, MenuItem, Snapshot } from '../../lib/types';
import { t, tr } from '../../lib/i18n';
import { Island, useBarCover } from '../main/Island';

const KIND_TEXT: Record<Snapshot['kind'], string> = {
  baseline: t('安装后自动'),
  manual: t('手动应用'),
  detected: t('自动 · 检测到软件改动'),
  restore: t('还原'),
};

const TAG: Record<ChangeAction, { label: string; bg: string; fg: string }> = {
  added: { label: t('新增#tag'), bg: 'var(--warning-soft)', fg: 'var(--warning-soft-text)' },
  disable: { label: t('关闭#tag'), bg: 'var(--neutral-soft)', fg: 'var(--neutral-soft-text)' },
  enable: { label: t('开启#tag'), bg: 'var(--on-soft)', fg: 'var(--on-soft-text)' },
  classicOn: { label: t('切换#tag'), bg: 'var(--info-soft)', fg: 'var(--info-soft-text)' },
  classicOff: { label: t('切换#tag'), bg: 'var(--info-soft)', fg: 'var(--info-soft-text)' },
  baseline: { label: t('基线'), bg: 'var(--neutral-soft)', fg: 'var(--neutral-soft-text)' },
  recovered: { label: t('中断'), bg: 'var(--danger-soft)', fg: 'var(--danger-soft-text)' },
  created: { label: t('添加#tag'), bg: 'var(--on-soft)', fg: 'var(--on-soft-text)' },
  removed: { label: t('删除#tag'), bg: 'var(--neutral-soft)', fg: 'var(--neutral-soft-text)' },
};

/** 时间线上的节点：一眼看出是自己改的、软件加的，还是还原 */
const NODE: Record<Snapshot['kind'], { icon: IconName; bg: string; fg: string }> = {
  manual: { icon: 'check', bg: 'var(--accent)', fg: 'var(--on-accent)' },
  detected: { icon: 'plus', bg: 'var(--warning-soft)', fg: 'var(--warning-soft-text)' },
  restore: { icon: 'undo', bg: 'var(--info-soft)', fg: 'var(--info-soft-text)' },
  baseline: { icon: 'pin', bg: 'var(--neutral-soft)', fg: 'var(--neutral-soft-text)' },
};

export function HistoryView() {
  const history = useStore((s) => s.history);
  const sel = useStore((s) => s.historySel);
  const select = useStore((s) => s.selectSnapshot);
  const compact = useCompact();
  const cover = useBarCover(true);

  const current = history.find((h) => h.id === sel) ?? history[0];
  const index = current ? history.indexOf(current) : -1;
  const list = useRef<HTMLDivElement>(null);
  const slide = useSlide(list, '.nav-item', current?.id);
  const days = useMemo(() => {
    const out: { day: string; snaps: Snapshot[] }[] = [];
    for (const s of history) {
      const day = dayText(s.time);
      if (out.at(-1)?.day === day) out.at(-1)!.snaps.push(s);
      else out.push({ day, snaps: [s] });
    }
    return out;
  }, [history]);

  return (
    <>
      <section className={`sheet flex flex-none flex-col overflow-hidden ${compact ? 'w-[256px]' : 'w-[312px]'}`} aria-label={t('快照')}>
        <header className="flex-none px-5 pt-4 pb-2">
          <h1 className="m-0 flex h-8 items-center text-[19px] font-semibold tracking-[-0.015em]">{t('快照')}</h1>
          <p className="m-0 mt-0.5 text-balance" style={{ color: 'var(--sub)' }}>
            {t('每次应用改动前自动拍一张，保留 30 天。')}
          </p>
        </header>
        <ScrollArea className="flex-1 [--bar-bottom:14px]" viewportClassName="px-2 pb-4" cover={compact ? cover : 0}>
          <div
            ref={list}
            className="relative isolate flex flex-col"
            onKeyDown={(e) => {
              if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
              e.preventDefault();
              const n = Math.max(0, Math.min(history.length - 1, index + (e.key === 'ArrowDown' ? 1 : -1)));
              select(history[n].id);
              e.currentTarget.querySelectorAll<HTMLElement>('button')[n]?.focus();
            }}
          >
            {/* 还原、撤销会在顶部插入新快照：下面的用弹簧滑下去，不要一下跳过去 */}
            <AnimatePresence initial={false} mode="popLayout">
              {days.flatMap(({ day, snaps }) => [
                <motion.div
                  key={day}
                  layout="position"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ layout: spring.height, opacity: fade(0.24) }}
                  className="px-3 pt-3 pb-1.5 text-[11px] font-medium"
                  style={{ color: 'var(--faint)' }}
                >
                  {day}
                </motion.div>,
                ...snaps.map((s, i) => <Entry key={s.id} snap={s} on={s.id === current?.id} slide={slide} line={i < snaps.length - 1} onSelect={() => select(s.id)} />),
              ])}
            </AnimatePresence>
          </div>
        </ScrollArea>
      </section>

      <section className="sheet relative min-w-0 flex-1 overflow-hidden">
        <ScrollArea className="h-full [--bar-top:14px] [--bar-bottom:14px]" viewportClassName="pb-5" cover={cover}>
          {current ? <Detail key={current.id} snap={current} history={history} /> : <NoHistory />}
        </ScrollArea>
        {!compact && <Island onlyRestart />}
      </section>
      {/* 窗口窄时右边这半放不下改动条，横跨两栏 */}
      {compact && <Island onlyRestart />}
    </>
  );
}

/** 时间线上的一张快照。line：下面还有同一天的，用线连到下一个 */
function Entry({ snap, on, slide, line, onSelect, ref }: { snap: Snapshot; on: boolean; slide: Slide; line: boolean; onSelect: () => void; ref?: Ref<HTMLButtonElement> }) {
  const node = NODE[snap.kind];
  return (
    <motion.button
      ref={ref}
      layout="position"
      initial={{ opacity: 0, y: -8 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0 }}
      transition={{ layout: spring.height, y: spring.height, opacity: fade(0.24) }}
      type="button"
      aria-current={on ? 'true' : undefined}
      tabIndex={on ? 0 : -1}
      onClick={onSelect}
      className="nav-item focus-inset relative flex min-h-[56px] w-full flex-none items-start gap-3 rounded-[10px] px-3 py-[9px] text-left"
    >
      {on && <Thumb slide={slide} className="rounded-[10px]" style={{ background: 'var(--sel)' }} />}
      {line && <span aria-hidden="true" className="absolute top-[40px] -bottom-[12px] left-[22.5px] w-px" style={{ background: 'var(--border-strong)' }} />}
      <span className="relative mt-2 flex h-[22px] w-[22px] flex-none items-center justify-center rounded-full" style={{ background: node.bg, color: node.fg }}>
        <Icon name={node.icon} size={12} strokeWidth={2.4} />
      </span>
      <span className="relative min-w-0 flex-1">
        <span className="flex items-baseline justify-between gap-2">
          <span className="line-clamp-2 font-medium">{tr(snap.title)}</span>
          <span className="tabular flex-none text-[12px]" style={{ color: 'var(--faint)' }}>
            {clock(snap.time)}
          </span>
        </span>
        <span className="mt-0.5 block truncate text-[12px]" style={{ color: 'var(--sub)' }}>
          {snap.kind === 'baseline' ? KIND_TEXT.baseline : `${t('{n} 项', { n: snap.changes.length })} · ${KIND_TEXT[snap.kind]}`}
        </span>
      </span>
    </motion.button>
  );
}

function Detail({ snap, history }: { snap: Snapshot; history: Snapshot[] }) {
  const undoChange = useStore((s) => s.undoChange);
  const restoreBefore = useStore((s) => s.restoreBefore);
  const focusItem = useStore((s) => s.focusItem);
  const scan = useStore((s) => s.scan);
  const [busy, setBusy] = useState<string | null>(null);

  const idx = history.indexOf(snap);
  // 还原到这次之前：撤销这次及之后的所有有效改动；回到最初状态则是撤销它之后的所有改动
  const isBaseline = snap.kind === 'baseline';
  const count = useMemo(
    () => history.slice(0, isBaseline ? idx : idx + 1).reduce((n, s) => n + s.changes.filter((c) => c.action !== 'baseline' && !c.undone).length, 0),
    [history, idx, isBaseline],
  );

  const run = async (key: string, f: () => Promise<unknown>) => {
    setBusy(key);
    try {
      await f();
    } finally {
      setBusy(null);
    }
  };

  return (
    <div>
      <div className="flex items-start gap-4 px-5 pt-4 pb-3">
        <div className="min-w-0 flex-1">
          <h2 className="m-0 truncate text-[19px] leading-8 font-semibold tracking-[-0.015em]">{tr(snap.title)}</h2>
          <div className="mt-0.5" style={{ color: 'var(--sub)' }}>
            {dayText(snap.time)} {clock(snap.time)} · {KIND_TEXT[snap.kind]}
          </div>
        </div>
        <ConfirmRestore
          label={isBaseline ? t('回到最初状态') : t('还原到这次之前')}
          question={isBaseline ? t('把 {n} 项改动都恢复到首次扫描时？', { n: count }) : t('撤销这次及之后的 {n} 项改动？', { n: count })}
          disabled={count === 0}
          onConfirm={() => run('restore', () => restoreBefore(snap.id))}
          busy={busy === 'restore'}
        />
      </div>

      {snap.changes.map((c, n) => (
        <ChangeRow
          key={c.id}
          c={c}
          index={n}
          busy={busy === c.id}
          item={c.itemId ? itemsById(scan).get(c.itemId) : undefined}
          onUndo={() => run(c.id, () => undoChange(snap.id, c.id))}
          onLocate={() => c.itemId && focusItem(c.itemId)}
        />
      ))}
      <p className="m-0 max-w-[560px] px-5 pt-4 text-[12px] leading-relaxed" style={{ color: 'var(--faint)' }}>
        {t('每条改动都记录了修改前的注册表值。单条撤销只影响这一项；整体还原会先自动拍一张当前快照，所以还原本身也能撤销。')}
      </p>
    </div>
  );
}

function ChangeRow({ c, index, busy, item, onUndo, onLocate }: { c: ChangeRecord; index: number; busy: boolean; item?: MenuItem; onUndo: () => void; onLocate: () => void }) {
  const tag = TAG[c.action];
  const isBase = c.action === 'baseline';
  const label = isBase ? '' : c.undone ? (c.action === 'added' ? t('重新开启') : t('重做')) : c.action === 'added' ? t('关闭它') : t('撤销');
  return (
    <div className="relative py-[3px]">
      {index > 0 && <div className="group-line" />}
      <div className="row min-h-[52px] py-1">
        <span className="row-slot">
          {item ? <ItemGlyph item={item} size={22} on={!c.undone} /> : <Icon name={isBase ? 'snapshot' : c.itemId ? 'window' : 'showMore'} size={16} style={{ color: 'var(--sub)' }} />}
        </span>
        <div className="min-w-0 flex-1" style={{ opacity: c.undone ? 0.5 : 1, transition: 'opacity .3s var(--ease-out)' }}>
          <div className="truncate">
            <span className="strike font-medium" data-on={c.undone}>
              {tr(c.name)}
            </span>
          </div>
          <div className="mt-0.5 line-clamp-2 text-[12px]" style={{ color: 'var(--faint)' }}>
            {tr(c.detail)}
          </div>
        </div>
        {item && (
          <button type="button" onClick={onLocate} className="on-hover btn-ghost h-7 flex-none rounded-full px-2.5 text-[12px]" style={{ color: 'var(--sub)' }}>
            {t('定位')}
          </button>
        )}
        <span className="flex-none rounded-[5px] px-1.5 py-[3px] text-[11px] leading-none font-medium whitespace-nowrap" style={{ background: tag.bg, color: tag.fg }}>
          {tag.label}
        </span>
        {!isBase && (
          <button
            type="button"
            onClick={onUndo}
            disabled={busy}
            className="btn-ghost flex h-7 min-w-[60px] flex-none items-center justify-center rounded-full px-3 text-[12px] whitespace-nowrap"
            style={{ boxShadow: 'inset 0 0 0 1px var(--border-strong)', color: c.undone ? 'var(--sub)' : 'var(--text)' }}
          >
            {busy ? <Spinner size={13} /> : label}
          </button>
        )}
      </div>
    </div>
  );
}

/**
 * 原地展开的确认按钮：点一下按钮变宽，露出问题和“确认还原”，不弹对话框。
 * 宽度用位移弹簧，内容淡入稍微延后。
 */
function ConfirmRestore({ label, question, disabled, busy, onConfirm }: { label: string; question: string; disabled?: boolean; busy?: boolean; onConfirm: () => void }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open]);

  return (
    <motion.div
      className="relative h-8 flex-none overflow-hidden rounded-full"
      initial={false}
      animate={{ width: open ? 340 : 'auto' }}
      transition={spring.move}
      style={{
        background: open ? 'var(--danger-soft)' : disabled ? 'var(--sel)' : 'transparent',
        boxShadow: `inset 0 0 0 1px ${open ? 'var(--danger-soft-border)' : disabled ? 'transparent' : 'var(--border-strong)'}`,
        transition: 'background-color .3s var(--ease-out), box-shadow .3s var(--ease-out)',
      }}
    >
      <button
        type="button"
        disabled={disabled || busy}
        onClick={() => setOpen(true)}
        className="btn-ghost relative flex h-full items-center justify-center rounded-full px-3.5 font-medium whitespace-nowrap"
        style={{
          color: disabled ? 'var(--faint)' : 'var(--text)',
          opacity: open ? 0 : 1,
          pointerEvents: open ? 'none' : 'auto',
          transition: 'opacity .18s var(--ease-out)',
        }}
        tabIndex={open ? -1 : 0}
      >
        {busy ? (
          <span className="flex items-center gap-2">
            <Spinner size={13} />
            {t('正在还原')}
          </span>
        ) : (
          label
        )}
      </button>
      <div
        className="absolute inset-y-0 left-0 flex w-[340px] items-center gap-1 pr-1 pl-3 whitespace-nowrap"
        style={{
          opacity: open ? 1 : 0,
          pointerEvents: open ? 'auto' : 'none',
          transform: `translateX(${open ? 0 : 16}px)`,
          transition: `opacity .26s var(--ease-out) ${open ? '.12s' : '0s'}, transform .5s var(--spring-move)`,
        }}
        aria-hidden={!open}
      >
        <span className="flex-1 truncate" style={{ color: 'var(--danger-soft-text)' }}>
          {question}
        </span>
        <button type="button" tabIndex={open ? 0 : -1} onClick={() => setOpen(false)} className="btn-ghost h-6 rounded-full px-2.5">
          {t('取消')}
        </button>
        <button
          type="button"
          tabIndex={open ? 0 : -1}
          onClick={() => {
            onConfirm();
            setOpen(false);
          }}
          className="h-6 rounded-full px-2.5 font-medium text-white"
          style={{ background: 'var(--danger)' }}
        >
          {t('确认还原')}
        </button>
      </div>
    </motion.div>
  );
}

function NoHistory() {
  return (
    <motion.div className="flex flex-col items-center pt-24 text-center" initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
      <span className="flex h-11 w-11 items-center justify-center rounded-xl" style={{ background: 'var(--sel)', color: 'var(--sub)' }}>
        <Icon name="snapshot" size={20} />
      </span>
      <div className="mt-3 font-medium">{t('还没有快照')}</div>
      <div className="mt-1" style={{ color: 'var(--sub)' }}>
        {t('第一次应用改动时会自动拍一张。')}
      </div>
    </motion.div>
  );
}
