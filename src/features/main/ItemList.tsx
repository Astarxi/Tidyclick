import { AnimatePresence, motion } from 'motion/react';
import { startTransition, useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Chips } from '../../components/Chips';
import { Icon } from '../../components/Icon';
import { ScrollArea } from '../../components/ScrollArea';
import { Switch } from '../../components/Switch';
import { SourceTile } from '../../components/Tiles';
import { Tooltip } from '../../components/Tooltip';
import { inPage, SCENES, twinHints, wordsOf } from '../../lib/format';
import { fade, spring } from '../../lib/motion';
import { effectiveEnabled, itemsById, useStore } from '../../lib/store';
import type { MenuItem, Page, Source } from '../../lib/types';
import { t, tr } from '../../lib/i18n';
import { useBarCover } from './Island';
import { ItemRow } from './ItemRow';
import { Welcome } from './Welcome';

interface Group {
  source: Source;
  items: MenuItem[];
}

function groupItems(items: MenuItem[]): Group[] {
  const map = new Map<string, Group>();
  for (const it of items) {
    const g = map.get(it.source.id);
    if (g) g.items.push(it);
    else map.set(it.source.id, { source: it.source, items: [it] });
  }
  // 第三方软件按名字排在前面，Windows 自带的放最后：要清理的多半是别的软件加的
  return [...map.values()].sort((a, b) => Number(a.source.system) - Number(b.source.system) || a.source.name.localeCompare(b.source.name, 'zh-CN'));
}

// 每个来源分组展开还是收起，按“位置 + 来源”记在本机：在“文件”里收起 Windows，不影响“发送到”。
// 没设过的：Windows 自带的收起，其余展开；但这一页只有 Windows 一组时展开，不然整页只剩一行标题。
// 以前只按来源记（不分位置），读不到新的就沿用旧的。
const GROUPS_KEY = 'tidyclick.groups';
const groupKey = (page: string, source: Source) => `${page}/${source.id}`;

function savedOpen(page: string, source: Source, alone: boolean): boolean {
  try {
    const all = JSON.parse(localStorage.getItem(GROUPS_KEY) ?? '{}') as Record<string, unknown>;
    const v = all[groupKey(page, source)] ?? all[source.id];
    if (typeof v === 'boolean') return v;
  } catch {
    // 读不了就用默认
  }
  return !source.system || alone;
}

function saveOpen(page: string, source: Source, open: boolean) {
  try {
    const all = JSON.parse(localStorage.getItem(GROUPS_KEY) ?? '{}') as Record<string, boolean>;
    all[groupKey(page, source)] = open;
    localStorage.setItem(GROUPS_KEY, JSON.stringify(all));
  } catch {
    // 存不了就只在这次生效
  }
}

/** 换到一页时先画这么多组，窗口里已经装满了；剩下的随后分批补上，软件特别多时换页也不会顿一下 */
const FIRST_GROUPS = 20;

/**
 * 列表第一次出现时一组一组浮上来。之后换位置、换筛选就直接换好：
 * 每点一次整列都移一遍，看着是在抖，也要等它停下来才能看
 */
let arrived = false;

/** 可以自己添加菜单项的位置 */
export const CUSTOM_SCENES: string[] = ['file', 'image', 'folder', 'background', 'drive'];

type Filter = 'all' | 'on' | 'off';

const matches = (i: MenuItem, words: string[]) => {
  if (!words.length) return true;
  const text = wordsOf(i).join(' ').toLowerCase();
  return words.every((w) => text.includes(w));
};

export function ItemList() {
  const page = useStore((s) => s.page);
  // 换一页就重新开始：筛选、滚动位置都不带过去
  return <Page key={page} page={page} />;
}

function Page({ page }: { page: Page }) {
  const status = useStore((s) => s.status);
  const scan = useStore((s) => s.scan);
  const focus = useStore((s) => s.focus);
  const pendingClassic = useStore((s) => s.pendingClassic);
  const setCustomDialog = useStore((s) => s.setCustomDialog);
  const cover = useBarCover();
  const vp = useRef<HTMLDivElement>(null);
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  /** 这次点过展开、收起的组，没点过的看存下的 */
  // 第一次用：还没看过说明，也没应用过改动。快照读到之前还说不准
  const welcome = useStore((s) => !s.welcomed && s.history.length > 0);
  const [folds, setFolds] = useState<Record<string, boolean>>({});

  const meta = page === 'all' ? null : SCENES.find((s) => s.id === page)!;
  // Win11 默认显示经典菜单时，没有“一级菜单”和“显示更多选项”之分；“新建”“发送到”是子菜单，也没有这个区别
  const showPill = !meta?.submenu && (scan?.os.win11 ?? true) && !(pendingClassic ?? scan?.classicMenu ?? false);

  const items = useMemo(() => (scan?.items ?? []).filter((i) => inPage(i, page)), [scan, page]);
  // 按已经生效的状态筛：在“开启”里关掉一项，应用之前它还留在原处，想反悔就再点一下
  const onCount = useMemo(() => items.filter((i) => i.enabled).length, [items]);
  const words = useMemo(() => query.toLowerCase().split(/\s+/).filter(Boolean), [query]);
  const groups = useMemo(() => groupItems(items.filter((i) => (filter === 'all' || i.enabled === (filter === 'on')) && matches(i, words))), [items, filter, words]);
  const narrowed = filter !== 'all' || words.length > 0;

  const [all, setAll] = useState(false);
  useEffect(() => startTransition(() => setAll(true)), []);

  useEffect(() => {
    if (status !== 'ready' || arrived) return;
    const timer = window.setTimeout(() => (arrived = true), 1200);
    return () => {
      window.clearTimeout(timer);
      arrived = true;
    };
  }, [status]);

  const isOpen = (g: Group) => words.length > 0 || (folds[g.source.id] ?? savedOpen(page, g.source, groups.length === 1));
  const flip = (g: Group) => {
    const next = !isOpen(g);
    setFolds((f) => ({ ...f, [g.source.id]: next }));
    saveOpen(page, g.source, next);
  };

  // 键盘上下移动时走的顺序：看得见的每一行
  const order = groups.flatMap((g) => (g.items.length === 1 || isOpen(g) ? g.items.map((i) => i.id) : []));
  useListKeys(vp, order);

  // 从命令面板、预览定位过来：先保证它没被筛掉、所在的组是展开的，再滚过去闪一下
  useEffect(() => {
    if (!focus) return;
    const target = itemsById(useStore.getState().scan).get(focus.itemId);
    if (!target) return;
    setFilter((f) => (f === 'all' || target.enabled === (f === 'on') ? f : 'all'));
    setQuery('');
    setFolds((f) => ({ ...f, [target.source.id]: true }));
    const timer = window.setTimeout(() => {
      const el = vp.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(focus.itemId)}"] .row`);
      if (!el) return;
      const box = vp.current!.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      if (r.top < box.top + 24 || r.bottom > box.bottom - 90) el.scrollIntoView({ block: 'center', behavior: 'smooth' });
      el.animate([{ background: 'var(--accent-soft)' }, { background: 'var(--accent-soft)', offset: 0.4 }, {}], { duration: 1200, easing: 'cubic-bezier(.22,1,.36,1)' });
    }, 120);
    return () => window.clearTimeout(timer);
  }, [focus]);

  return (
    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header className="flex-none px-5 pt-4 pb-2">
        <div className="flex h-8 items-center gap-2">
          <h1 className="m-0 truncate text-[19px] font-semibold tracking-[-0.015em]">{meta?.title ?? t('全部软件的菜单项')}</h1>
          {meta?.note && (
            <Tooltip wide label={meta.note}>
              <span className="flex h-6 w-6 items-center justify-center rounded-md" style={{ color: 'var(--faint)' }}>
                <Icon name="info" size={14} strokeWidth={1.9} />
              </span>
            </Tooltip>
          )}
          <span className="flex-1" />
          {CUSTOM_SCENES.includes(page) && status === 'ready' && (
            <button type="button" onClick={() => setCustomDialog({ scenes: [page as MenuItem['scenes'][number]] })} className="btn-ghost -mr-2 flex h-8 flex-none items-center gap-1.5 rounded-full px-2.5" style={{ color: 'var(--sub)' }}>
              <Icon name="plus" size={14} strokeWidth={2} />
              {t('添加菜单项#button')}
            </button>
          )}
        </div>
        <div className="mt-2.5 flex items-center gap-3">
          <Chips<Filter>
            label={t('筛选')}
            value={filter}
            onChange={setFilter}
            options={[
              { value: 'all', label: t('全部'), count: items.length },
              { value: 'on', label: t('开启#state'), count: onCount },
              { value: 'off', label: t('关闭#state'), count: items.length - onCount },
            ]}
          />
          <span className="flex-1" />
          <FilterField value={query} onChange={setQuery} />
        </div>
      </header>

      <ScrollArea ref={vp} className="flex-1 [--bar-bottom:max(14px,calc(var(--card,0px)-16px))]" viewportClassName="pt-1 pb-[max(20px,var(--card,0px))]" cover={cover}>
        <AnimatePresence initial={false}>{status === 'ready' && welcome && <Welcome key="welcome" />}</AnimatePresence>
        {status === 'loading' && <Skeleton />}
        {status === 'ready' && groups.length === 0 && (narrowed ? <NoMatch onClear={() => (setFilter('all'), setQuery(''))} /> : <Empty />)}
        {status === 'ready' && (
          <div key={filter}>
            {(all || focus ? groups : groups.slice(0, FIRST_GROUPS)).map((g, i) => (
              <GroupBlock key={g.source.id} group={g} index={i} page={page} showPill={showPill} query={words.length === 1 ? words[0] : query} open={isOpen(g)} onFlip={() => flip(g)} />
            ))}
          </div>
        )}
      </ScrollArea>
    </main>
  );
}

/** 列表里的就地筛选：Ctrl+F 聚焦，Esc 清空。平时窄，用的时候变宽 */
function FilterField({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  const [focused, setFocused] = useState(false);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== 'f') return;
      e.preventDefault();
      ref.current?.focus();
      ref.current?.select();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  return (
    <motion.label
      className="filter-field flex h-[30px] items-center gap-2 rounded-full pr-1 pl-3"
      data-focus={focused}
      initial={false}
      animate={{ width: focused || value ? 220 : 148 }}
      transition={spring.move}
    >
      <Icon name="search" size={13} strokeWidth={2.1} style={{ color: 'var(--faint)' }} />
      <input
        ref={ref}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onKeyDown={(e) => {
          if (e.key !== 'Escape') return;
          e.stopPropagation();
          if (value) onChange('');
          else ref.current?.blur();
        }}
        aria-label={t('在这一页里筛选')}
        placeholder={t('筛选')}
        spellCheck={false}
        autoComplete="off"
        className="h-full min-w-0 flex-1 border-0 bg-transparent text-[12.5px] outline-none placeholder:text-[var(--faint)]"
      />
      {value && (
        <button type="button" aria-label={t('清空筛选')} onClick={() => (onChange(''), ref.current?.focus())} className="icon-btn flex h-[22px] w-[22px] flex-none items-center justify-center rounded-full">
          <Icon name="close" size={12} strokeWidth={2.2} />
        </button>
      )}
    </motion.label>
  );
}

/**
 * 一个来源软件。只有一项时就是一行，不再单写标题；有好几项时标题上带一个总开关。
 * 只订阅这组关了几项、有几项没应用，别的组里拨开关不会让这组重画。
 */
function GroupBlock({ group, index, page, showPill, query, open, onFlip }: { group: Group; index: number; page: Page; showPill: boolean; query: string; open: boolean; onFlip: () => void }) {
  const hints = useMemo(() => twinHints(group.items), [group.items]);
  const single = group.items.length === 1;
  return (
    <section className={`${arrived ? '' : 'group-in'} relative py-[3px]`} style={{ '--i': Math.min(index, 12) } as CSSProperties}>
      {index > 0 && <div className="group-line" />}
      {single ? (
        <ItemRow item={group.items[0]} page={page} as="solo" showPill={showPill} query={query} />
      ) : (
        <>
          <GroupHead group={group} open={open} onFlip={onFlip} />
          <AnimatePresence initial={false}>
            {open && (
              <motion.div
                key="body"
                id={`group-${group.source.id}`}
                className="overflow-hidden"
                initial={{ height: 0, opacity: 0 }}
                animate={{ height: 'auto', opacity: 1, transition: { height: spring.height, opacity: fade(0.24) } }}
                exit={{ height: 0, opacity: 0, transition: { height: spring.height, opacity: fade(0.16) } }}
              >
                {/* 重新扫描后多出或少了的项，高度用弹簧展开、收起 */}
                <AnimatePresence initial={false}>
                  {group.items.map((it) => (
                    <ItemRow key={it.id} item={it} page={page} as="child" showPill={showPill} hint={hints.get(it.id)} query={query} />
                  ))}
                </AnimatePresence>
                <div className="h-1.5" />
              </motion.div>
            )}
          </AnimatePresence>
        </>
      )}
    </section>
  );
}

function GroupHead({ group, open, onFlip }: { group: Group; open: boolean; onFlip: () => void }) {
  const setMany = useStore((s) => s.setMany);
  // 锁住的项（应用自带、Windows 不让关的）不算在总开关里
  const free = group.items.filter((i) => !i.locked);
  const off = useStore((s) => free.filter((i) => !effectiveEnabled(i, s.pending)).length);
  const waiting = useStore((s) => group.items.filter((i) => i.id in s.pending).length);
  const state = off === 0 ? true : off === free.length ? false : 'mixed';
  const label = off === free.length ? t('开启「{name}」的 {n} 项', { name: tr(group.source.name), n: free.length }) : t('关闭「{name}」的 {n} 项', { name: tr(group.source.name), n: free.length });
  return (
    <div className="row" style={{ height: 42 }}>
      <button type="button" onClick={onFlip} aria-expanded={open} aria-controls={`group-${group.source.id}`} className="row-main focus-inset text-left">
        <span className="row-slot">
          <SourceTile source={group.source} size={22} />
        </span>
        <span className="flex min-w-0 flex-1 items-center gap-2">
          <span className="truncate font-semibold">{tr(group.source.name)}</span>
          <span className="tabular flex-none text-[12px]" style={{ color: 'var(--faint)' }}>
            {t('{n} 项', { n: group.items.length })}
          </span>
          <Icon name="chevron" size={13} strokeWidth={2.2} style={{ color: 'var(--faint)', transform: open ? 'rotate(90deg)' : 'none', transition: 'transform .42s var(--spring-move)' }} />
        </span>
        <span className="tabular flex-none text-[12px]" style={{ color: waiting ? 'var(--text-2)' : 'var(--faint)' }}>
          {waiting > 0 ? t('{n} 项未应用', { n: waiting }) : off > 0 ? t('已关 {n}', { n: off }) : ''}
        </span>
      </button>
      {free.length > 0 && (
        <Tooltip label={label} side="top">
          <span className="flex flex-none pl-1">
            <Switch checked={state} onChange={() => setMany(group.items, state === false)} label={label} />
          </span>
        </Tooltip>
      )}
    </div>
  );
}

/** 列表的键盘操作：↑ ↓ 在行间移动，空格开关，Esc 取消选中 */
function useListKeys(vp: React.RefObject<HTMLDivElement | null>, order: string[]) {
  const latest = useRef(order);
  latest.current = order;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = useStore.getState();
      if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
      if (s.view !== 'main' || s.paletteOpen || s.settingsOpen || s.confirm || s.needElevation || s.customDialog) return;
      const el = document.activeElement as HTMLElement | null;
      const here = !el || el === document.body || el.classList.contains('row-main');
      if (e.key === 'Escape' && s.details) {
        s.setDetails(null);
        return;
      }
      // 刚用鼠标点过某一行的开关，焦点还在开关上：方向键从那一行接着走
      const inRow = el?.closest<HTMLElement>('[data-item]')?.dataset.item;
      if (!here && !inRow) return;
      if (here && e.key === ' ' && s.details && !el?.hasAttribute('aria-expanded')) {
        const item = itemsById(s.scan).get(s.details);
        if (!item) return;
        e.preventDefault();
        s.toggle(item);
        return;
      }
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      const ids = latest.current;
      if (!ids.length) return;
      e.preventDefault();
      const from = s.details ?? inRow;
      const at = from ? ids.indexOf(from) : -1;
      const next = ids[at < 0 ? (e.key === 'ArrowDown' ? 0 : ids.length - 1) : Math.min(ids.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)))];
      s.setDetails(next);
      const row = vp.current?.querySelector<HTMLElement>(`[data-item="${CSS.escape(next)}"]`);
      row?.querySelector<HTMLElement>('.row-main')?.focus({ preventScroll: true });
      const box = vp.current?.getBoundingClientRect();
      const r = row?.getBoundingClientRect();
      if (!box || !r || !vp.current) return;
      if (r.top < box.top + 12) vp.current.scrollBy({ top: r.top - box.top - 12 });
      else if (r.bottom > box.bottom - 80) vp.current.scrollBy({ top: r.bottom - box.bottom + 80 });
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [vp]);
}

function Skeleton() {
  return (
    <div aria-label={t('正在扫描右键菜单')}>
      {[62, 44, 54, 38, 58, 48, 40, 52, 36, 46].map((w, i) => (
        <div key={i} className="relative flex h-[50px] items-center gap-3 px-5">
          {i > 0 && <div className="group-line" />}
          <div className="skeleton h-[22px] w-[22px] rounded-md" />
          <div className="flex-1">
            <div className="skeleton h-3 rounded" style={{ width: `${w}%` }} />
          </div>
          <div className="skeleton h-5 w-9 rounded-full" />
        </div>
      ))}
    </div>
  );
}

function Blank({ icon, title, text, children }: { icon: 'check' | 'search'; title: string; text: string; children?: React.ReactNode }) {
  return (
    <motion.div className="flex flex-col items-center px-6 pt-20 text-center" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.2) }}>
      <span className="flex h-11 w-11 items-center justify-center rounded-xl" style={{ background: 'var(--sel)', color: 'var(--sub)' }}>
        <Icon name={icon} size={20} />
      </span>
      <div className="mt-3 font-medium">{title}</div>
      <div className="mt-1 max-w-[340px]" style={{ color: 'var(--sub)' }}>
        {text}
      </div>
      {children}
    </motion.div>
  );
}

const Empty = () => <Blank icon="check" title={t('这里很干净')} text={t('没有软件往这个位置的右键菜单里加东西。')} />;

const NoMatch = ({ onClear }: { onClear: () => void }) => (
  <Blank icon="search" title={t('没有符合的菜单项')} text={t('换个词，或者看看全部。')}>
    <button type="button" onClick={onClear} className="btn-ghost mt-3 h-8 rounded-full px-3.5" style={{ boxShadow: 'inset 0 0 0 1px var(--border-strong)' }}>
      {t('显示全部')}
    </button>
  </Blank>
);
