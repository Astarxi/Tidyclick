import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../../components/Icon';
import { ScrollArea } from '../../components/ScrollArea';
import { AppImg, guessIcon, itemIcon, MenuIconTile, SourceTile } from '../../components/Tiles';
import { relTime, scenesText, typesFirst, whereText, wordsOf } from '../../lib/format';
import type { IconName } from '../../lib/icons';
import { away, easeOut, fade, pose, spring } from '../../lib/motion';
import { effectiveEnabled, useStore } from '../../lib/store';
import type { MenuItem, Source } from '../../lib/types';
import { t, tr } from '../../lib/i18n';

const ROW = 44;
const HEAD = 30;
const MAX_H = 420;
const INPUT_H = 52;
const FOOT_H = 40;
const WIDTH = 640;
const TOP = 7;

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** 标题栏上搜索框的位置：面板从它长出来，收起时缩回去 */
function triggerBox(): Box {
  const r = document.querySelector('[data-search-trigger]')?.getBoundingClientRect();
  return r?.width ? { left: r.left, top: r.top, width: r.width, height: r.height } : { left: window.innerWidth / 2 - 190, top: TOP, width: 380, height: 30 };
}

/** 打开后的横向位置：以搜索框为中心，不超出窗口 */
function openBox(from: Box) {
  const width = Math.min(WIDTH, window.innerWidth - 48);
  const left = from.left + from.width / 2 - width / 2;
  return { left: Math.max(24, Math.min(left, window.innerWidth - 24 - width)), width };
}

type Result =
  | { kind: 'item'; key: string; item: MenuItem }
  | { kind: 'source'; key: string; source: Source; items: MenuItem[] }
  | { kind: 'action'; key: string; title: string; meta: string; icon: IconName; run: () => void; pill?: string; on?: boolean };

interface Section {
  title: string;
  rows: Result[];
}

const norm = (s: string) => s.toLowerCase().replace(/\s+/g, ' ').trim();

/**
 * 第一次打开面板时要挂载几十行结果、解码软件图标，会卡一两帧。
 * 扫描完成后趁空闲在屏幕外悄悄挂载一次，再卸掉，真正打开时就是热的。
 */
function useWarmup() {
  const ready = useStore((s) => s.status === 'ready');
  const [warm, setWarm] = useState<'todo' | 'on' | 'done'>('todo');
  useEffect(() => {
    if (!ready || warm !== 'todo') return;
    const id = requestIdleCallback(() => setWarm('on'), { timeout: 3000 });
    return () => cancelIdleCallback(id);
  }, [ready, warm]);
  useEffect(() => {
    if (warm !== 'on') return;
    let r2 = 0;
    const r1 = requestAnimationFrame(() => (r2 = requestAnimationFrame(() => setWarm('done'))));
    return () => {
      cancelAnimationFrame(r1);
      cancelAnimationFrame(r2);
    };
  }, [warm]);
  return warm === 'on';
}

const noop = () => {};

export function CommandPalette() {
  const open = useStore((s) => s.paletteOpen);
  const setPalette = useStore((s) => s.setPalette);
  const warming = useWarmup();
  return (
    <>
    {warming && !open && (
      <div aria-hidden="true" inert className="pointer-events-none fixed top-0 left-[-10000px] opacity-0">
        <Panel onClose={noop} warm />
      </div>
    )}
    <AnimatePresence>
      {open && (
        <motion.div key="palette" className="fixed inset-0 z-50" initial={{ opacity: 1 }} exit={{ opacity: 1, transition: { duration: 0.34 } }}>
          <motion.div
            className="scrim absolute inset-0"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, transition: { duration: 0.3, ease: easeOut } }}
            exit={{ opacity: 0, transition: { duration: 0.18, ease: easeOut } }}
            onClick={() => setPalette(false)}
          />
          <Panel onClose={() => setPalette(false)} />
        </motion.div>
      )}
    </AnimatePresence>
    </>
  );
}

function Panel({ onClose, warm = false }: { onClose: () => void; warm?: boolean }) {
  const scan = useStore((s) => s.scan);
  const pending = useStore((s) => s.pending);
  const pendingClassic = useStore((s) => s.pendingClassic);
  const history = useStore((s) => s.history);
  const toggle = useStore((s) => s.toggle);
  const setMany = useStore((s) => s.setMany);
  const setPendingClassic = useStore((s) => s.setPendingClassic);
  const focusItem = useStore((s) => s.focusItem);
  const setView = useStore((s) => s.setView);
  const setPage = useStore((s) => s.setPage);
  const rescan = useStore((s) => s.rescan);
  const selectSnapshot = useStore((s) => s.selectSnapshot);

  // 窗口在面板开着时改了大小：横向跟着挪
  const [from, setFrom] = useState(triggerBox);
  useEffect(() => {
    const on = () => setFrom(triggerBox());
    window.addEventListener('resize', on);
    return () => window.removeEventListener('resize', on);
  }, []);
  const to = openBox(from);

  const [q, setQ] = useState('');
  const [hi, setHi] = useState(0);
  const [flip, setFlip] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const vp = useRef<HTMLDivElement>(null);
  const pointerMoved = useRef(false);

  useEffect(() => {
    if (!warm) input.current?.focus();
  }, [warm]);

  const sections = useMemo<Section[]>(() => {
    const items = scan?.items ?? [];
    const query = norm(q);
    const match = (...parts: string[]) => !query || query.split(' ').every((w) => norm(parts.join(' ')).includes(w));

    const itemRows: Result[] = items
      .filter((i) => match(...wordsOf(i), scenesText(i.scenes)))
      .slice(0, query ? 40 : 12)
      .map((item) => ({ kind: 'item', key: `i:${item.id}`, item }));

    const bySource = new Map<string, { source: Source; items: MenuItem[] }>();
    for (const i of items) {
      const g = bySource.get(i.source.id) ?? { source: i.source, items: [] };
      g.items.push(i);
      bySource.set(i.source.id, g);
    }
    const sources = [...bySource.values()].filter((g) => match(g.source.name, g.source.publisher, tr(g.source.publisher)));
    const sourceRows: Result[] = sources.slice(0, 6).map((g) => ({ kind: 'source', key: `s:${g.source.id}`, ...g }));

    const actions: Result[] = [];
    // 查到某个软件时，给一个“全部关闭”
    for (const g of query ? sources.filter((s) => !s.source.system).slice(0, 2) : []) {
      const anyOn = g.items.some((i) => effectiveEnabled(i, pending));
      actions.push({
        kind: 'action',
        key: `a:off:${g.source.id}`,
        title: anyOn ? t('关闭 {name} 添加的全部菜单项', { name: g.source.name }) : t('重新开启 {name} 的全部菜单项', { name: g.source.name }),
        meta: t('{n} 项', { n: g.items.length }),
        icon: 'power',
        run: () => setMany(g.items, !anyOn),
      });
    }
    const pages: { key: string; title: string; words: string; icon: IconName; run: () => void }[] = [
      { key: 'a:all', title: t('查看全部软件'), words: '全部 所有 软件 all apps', icon: 'stack', run: () => setPage('all') },
      { key: 'a:history', title: t('打开快照'), words: '历史 改动 快照 history snapshots', icon: 'history', run: () => setView('history') },
      { key: 'a:rescan', title: t('重新扫描'), words: '刷新 扫描 rescan refresh f5', icon: 'refresh', run: () => void rescan() },
    ];
    for (const p of pages) if (match(p.words, p.title)) actions.push({ kind: 'action', key: p.key, title: p.title, meta: '', icon: p.icon, run: () => (p.run(), onClose()) });
    const lastSnap = history.find((h) => h.kind !== 'baseline' && h.kind !== 'detected');
    if (lastSnap && match('还原 快照 撤销 undo restore 上一次', lastSnap.title)) {
      actions.push({
        kind: 'action',
        key: 'a:restore',
        title: t('还原上一次快照'),
        meta: relTime(lastSnap.time),
        icon: 'undo',
        run: () => {
          selectSnapshot(lastSnap.id);
          setView('history');
          onClose();
        },
      });
    }
    if (scan?.os.win11 && match('经典 win10 更多选项 classic 默认 菜单 样式')) {
      const on = pendingClassic ?? scan.classicMenu;
      actions.push({
        kind: 'action',
        key: 'a:classic',
        title: t('Win11 默认显示经典菜单'),
        meta: '',
        icon: 'showMore',
        pill: on ? t('已开启') : t('已关闭'),
        on,
        run: () => setPendingClassic(!on),
      });
    }

    const found = { title: t('菜单项'), rows: itemRows };
    const doing = { title: t('操作'), rows: actions };
    // 还没打字时先给能去的地方：这时按回车不该把随便哪一项关掉
    return (query ? [found, { title: t('软件'), rows: sourceRows }, doing] : [doing, found]).filter((s) => s.rows.length > 0);
  }, [scan, q, pending, pendingClassic, history, setMany, setPendingClassic, selectSnapshot, setView, setPage, rescan, onClose]);

  const flat = useMemo(() => sections.flatMap((s) => s.rows), [sections]);
  const total = flat.length;
  const hiSafe = Math.min(hi, Math.max(0, total - 1));

  // 每一行的 y 位置，用于高亮块定位和键盘滚动
  const ys = useMemo(() => {
    const out: number[] = [];
    let y = 0;
    for (const s of sections) {
      y += HEAD;
      for (let i = 0; i < s.rows.length; i++) {
        out.push(y);
        y += ROW;
      }
    }
    return { rows: out, height: y };
  }, [sections]);

  const listH = total === 0 ? 96 : Math.min(MAX_H, ys.height + 16);

  const reveal = (i: number) => {
    const el = vp.current;
    if (!el) return;
    const top = ys.rows[i] + 8;
    const bottom = top + ROW;
    if (top < el.scrollTop + 8) el.scrollTo({ top: Math.max(0, top - HEAD - 8), behavior: 'smooth' });
    else if (bottom > el.scrollTop + el.clientHeight - 8) el.scrollTo({ top: bottom - el.clientHeight + 16, behavior: 'smooth' });
  };

  useLayoutEffect(() => {
    vp.current?.scrollTo({ top: 0 });
  }, [q]);

  const activate = (r: Result | undefined, how: 'enter' | 'tab') => {
    if (!r) return;
    if (r.kind === 'item') {
      if (how === 'tab') {
        focusItem(r.item.id);
        onClose();
      } else if (!r.item.locked) toggle(r.item);
    } else if (r.kind === 'source') {
      // 软件的菜单项可能分在好几个位置，到“全部软件”里才看得全
      setPage('all');
      focusItem(r.items[0].id);
      onClose();
    } else r.run();
  };

  let index = 0;

  return (
    <motion.div
      role="dialog"
      aria-modal="true"
      aria-label={t('命令面板')}
      className="palette absolute overflow-hidden"
      initial={{ ...from, borderRadius: from.height / 2 }}
      animate={{ ...to, top: from.top, height: INPUT_H + listH + FOOT_H, borderRadius: 22, transition: { ...spring.pop, height: spring.height, borderRadius: fade(0.3) } }}
      exit={{ ...from, borderRadius: from.height / 2, opacity: 0, transition: { duration: 0.3, ease: easeOut, opacity: { duration: 0.12, delay: 0.18 } } }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          onClose();
        } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          if (!total) return;
          const n = (hiSafe + (e.key === 'ArrowDown' ? 1 : -1) + total) % total;
          pointerMoved.current = false;
          setHi(n);
          reveal(n);
        } else if (e.key === 'Enter') {
          e.preventDefault();
          activate(flat[hiSafe], 'enter');
        } else if (e.key === 'Tab') {
          e.preventDefault();
          activate(flat[hiSafe], 'tab');
        }
      }}
    >
      {/* 输入框跟着外框一起变宽，放大镜始终贴着左边 */}
      <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.2) }} exit={{ opacity: 0, transition: fade(0.12) }}>
        <label className="flex flex-none items-center gap-3 px-[18px]" style={{ height: INPUT_H, borderBottom: '1px solid var(--float-border)' }}>
          <span style={{ color: 'var(--sub)' }}>
            <Icon name="search" size={18} strokeWidth={2} />
          </span>
          <span className="sr-only">{t('搜索')}</span>
          <input
            ref={input}
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setHi(0);
              setFlip((f) => f + 1);
            }}
            placeholder={t('搜索菜单项、软件、文件类型或操作')}
            spellCheck={false}
            autoComplete="off"
            className="h-full flex-1 border-0 bg-transparent text-[15px] outline-none placeholder:text-[var(--faint)]"
            style={{ color: 'var(--text)', caretColor: 'var(--accent)' }}
          />
          <span className="kbd">Esc</span>
        </label>
      </motion.div>
      {/* 结果一开始就是最终的宽度，居中放着，外框撑开时露出来，不跟着重新排版 */}
      <motion.div
        className="absolute bottom-0 left-1/2 flex flex-col"
        style={{ top: INPUT_H, width: to.width, x: '-50%' }}
        initial={{ opacity: 0 }}
        animate={{ opacity: 1, transition: fade(0.24, 0.05) }}
        exit={{ opacity: 0, transition: fade(0.12) }}
      >
        <div className="relative min-h-0 flex-1">
          <ScrollArea ref={vp} className="h-full" viewportClassName="pt-2 pr-3.5 pb-2 pl-2">
            <div className="relative" onPointerMove={() => (pointerMoved.current = true)}>
              {total > 0 && (
                <motion.div
                  aria-hidden="true"
                  className="absolute inset-x-0 top-0 rounded-[9px]"
                  style={{ height: ROW, background: 'var(--hover-strong)', boxShadow: 'inset 0 0 0 1px var(--border)' }}
                  initial={false}
                  animate={{ y: ys.rows[hiSafe] ?? 0 }}
                  transition={spring.move}
                />
              )}
              {sections.map((s) => (
                <div key={s.title}>
                  <motion.div
                    key={`${s.title}-${flip}`}
                    className="flex items-end px-2.5 pb-[7px] text-[11px] font-medium tracking-[.04em]"
                    style={{ height: HEAD, color: 'var(--faint)' }}
                    initial={{ opacity: 0, transform: away(6) }}
                    animate={{ opacity: 1, transform: pose(0), transition: { duration: 0.4, delay: index * 0.022, ease: easeOut } }}
                  >
                    {s.title}
                  </motion.div>
                  {s.rows.map((r) => {
                    const i = index++;
                    return (
                      <ResultRow
                        key={`${r.key}-${flip}`}
                        r={r}
                        query={q}
                        delay={Math.min(i, 12) * 0.022}
                        pending={pending}
                        onHover={() => {
                          if (pointerMoved.current && hiSafe !== i) setHi(i);
                        }}
                        onClick={() => {
                          setHi(i);
                          activate(r, 'enter');
                        }}
                      />
                    );
                  })}
                </div>
              ))}
              {total === 0 && (
                <motion.div className="px-7 pt-7 text-center" style={{ color: 'var(--sub)' }} initial={{ opacity: 0 }} animate={{ opacity: 1, transition: { duration: 0.3 } }}>
                  {t('没有匹配项。试试软件名，比如“Git”。')}
                </motion.div>
              )}
            </div>
          </ScrollArea>
        </div>

        <div className="flex flex-none items-center gap-4 px-[18px] text-[12px]" style={{ height: FOOT_H, borderTop: '1px solid var(--float-border)', color: 'var(--sub)' }}>
          <span>{t('↑ ↓ 选择')}</span>
          <span>{flat[hiSafe]?.kind === 'item' ? t('Enter 开关') : t('Enter 打开')}</span>
          <span>{t('Tab 定位到这一项')}</span>
          <span className="flex-1" />
          <span className="tabular">{t('共 {n} 条结果', { n: total })}</span>
        </div>
      </motion.div>
    </motion.div>
  );
}

function ResultRow({ r, query, delay, pending, onHover, onClick }: { r: Result; query: string; delay: number; pending: Record<string, boolean>; onHover: () => void; onClick: () => void }) {
  let tile: React.ReactNode;
  let title: string;
  let meta: string;
  /** 右边的开关状态。开着的只写字，关着的才垫底色：一眼看得到的应该是不寻常的那几个 */
  let pill: string | undefined;
  let on: boolean | undefined;

  if (r.kind === 'item') {
    on = effectiveEnabled(r.item, pending);
    tile = <ItemTile item={r.item} />;
    title = r.item.name;
    meta = `${tr(r.item.source.name)} · ${whereText(r.item.scenes, typesFirst(r.item.fileTypes, query))}`;
    pill = on ? t('已开启') : t('已关闭');
  } else if (r.kind === 'source') {
    tile = <SourceTile source={r.source} size={28} />;
    title = tr(r.source.name);
    meta = t('{n} 个菜单项', { n: r.items.length });
  } else {
    tile = <IconTile icon={r.icon} />;
    title = r.title;
    meta = r.meta;
    pill = r.pill;
    on = r.on;
  }

  return (
    <motion.button
      type="button"
      tabIndex={-1}
      onPointerMove={onHover}
      onClick={onClick}
      className="relative flex w-full items-center gap-3 rounded-[9px] px-2.5 text-left"
      style={{ height: ROW }}
      initial={{ opacity: 0, transform: away(6) }}
      animate={{ opacity: 1, transform: pose(0), transition: { duration: 0.4, delay, ease: easeOut } }}
    >
      {tile}
      <span className="min-w-0 flex-1 truncate font-medium">{title}</span>
      {meta && (
        <span className="text-[12px] whitespace-nowrap" style={{ color: 'var(--sub)' }}>
          {meta}
        </span>
      )}
      {pill && (
        <span
          className="w-[52px] flex-none rounded-full py-[3px] text-center text-[11px] whitespace-nowrap"
          style={{
            background: on ? 'transparent' : 'var(--neutral-soft)',
            color: on ? 'var(--faint)' : 'var(--text-2)',
            transition: 'background-color .3s var(--ease-out), color .3s var(--ease-out)',
          }}
        >
          {pill}
        </span>
      )}
    </motion.button>
  );
}

/** 和列表里同一套规则，见 ItemGlyph */
function ItemTile({ item }: { item: MenuItem }) {
  const img = itemIcon(item);
  if (img) return <AppImg src={img} size={28} />;
  if (item.menuIcon && !item.source.system) return <MenuIconTile src={item.menuIcon} size={28} />;
  return item.source.system ? <IconTile icon={guessIcon(item)} /> : <SourceTile source={item.source} size={28} />;
}

function IconTile({ icon }: { icon: IconName }) {
  return (
    <span className="flex h-7 w-7 flex-none items-center justify-center rounded-[7px]" style={{ background: 'var(--neutral-soft)', color: 'var(--text-2)' }}>
      <Icon name={icon} size={16} />
    </span>
  );
}
