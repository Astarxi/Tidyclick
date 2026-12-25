import { AnimatePresence, motion } from 'motion/react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Counter } from '../../components/Counter';
import { Icon } from '../../components/Icon';
import { Segmented } from '../../components/Segmented';
import { AppImg, guessIcon, itemIcon } from '../../components/Tiles';
import { Tooltip } from '../../components/Tooltip';
import { inPage, SCENES } from '../../lib/format';
import { useNarrow } from '../../lib/hooks';
import { away, fade, pose, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import { Inspector } from './Inspector';
import { PreviewCanvas } from './PreviewCanvas';
import { SIDEBAR } from './Sidebar';
import { buildPreview, childRows, countRows, extendedItems, hasQuickBar, hiddenByApp, hiddenByType, holds, idsIn, isSubmenuScene, LABELED_BUILD, placeFlyout, quickBar, sampleExt, type Flyout, type PreviewMode, type PreviewOpts, type PreviewRow } from './previewModel';
import { t } from '../../lib/i18n';
import type { IconName } from '../../lib/icons';
import type { MenuIcon, ScanResult, Scene } from '../../lib/types';

const WIDTH_KEY = 'tidyclick.previewWidth';
const DEFAULT_WIDTH = 400;
const MIN_WIDTH = 330;
/** 列表至少要留的宽度，加上几栏之间的空隙 */
const MIN_LIST = 460;

const maxWidth = (sidebar: number) => Math.max(MIN_WIDTH, Math.min(820, window.innerWidth - sidebar - MIN_LIST));

function savedWidth() {
  try {
    const w = Number(localStorage.getItem(WIDTH_KEY));
    return Number.isFinite(w) && w > 0 ? w : DEFAULT_WIDTH;
  } catch {
    return DEFAULT_WIDTH;
  }
}

/** 预览栏的宽度：拖左边的分隔线调整，记住；窗口变窄时先保证列表够宽 */
function usePreviewWidth() {
  const max = maxWidth(useNarrow() ? SIDEBAR.slim : SIDEBAR.wide);
  const clampWidth = (w: number) => Math.round(Math.min(Math.max(w, MIN_WIDTH), max));
  const [wanted, setWanted] = useState(savedWidth);
  const [, setWin] = useState(0);
  useEffect(() => {
    const on = () => setWin(window.innerWidth);
    window.addEventListener('resize', on);
    return () => window.removeEventListener('resize', on);
  }, []);
  const save = (w: number) => {
    try {
      if (w === DEFAULT_WIDTH) localStorage.removeItem(WIDTH_KEY);
      else localStorage.setItem(WIDTH_KEY, String(w));
    } catch {
      // 存不下就只这次有效
    }
  };
  return { width: clampWidth(wanted), max, setWidth: (w: number) => setWanted(clampWidth(w)), save: (w: number) => save(clampWidth(w)) };
}

/** 预览栏左边的分隔线：拖动改宽度，双击恢复默认，也能用左右方向键 */
function ResizeHandle({ width, max, setWidth, save }: ReturnType<typeof usePreviewWidth>) {
  const drag = useRef<{ x: number; w: number } | null>(null);
  const [active, setActive] = useState(false);
  const last = useRef(width);
  last.current = width;
  const end = () => {
    if (!drag.current) return;
    drag.current = null;
    setActive(false);
    document.body.style.removeProperty('cursor');
    document.body.style.removeProperty('user-select');
    save(last.current);
  };
  // 拖到一半这一栏被收起（窗口变窄）时，把鼠标样式还原
  useEffect(() => end, []);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={t('调整预览宽度')}
      aria-valuenow={width}
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={max}
      tabIndex={0}
      className="resize-handle absolute inset-y-0 -left-2 z-10 w-2 cursor-col-resize outline-none"
      data-active={active || undefined}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, w: width };
        setActive(true);
        document.body.style.cursor = 'col-resize';
        document.body.style.userSelect = 'none';
      }}
      // 分隔线在预览栏左边：往左拖是变宽
      onPointerMove={(e) => drag.current && setWidth(drag.current.w + drag.current.x - e.clientX)}
      onPointerUp={end}
      onPointerCancel={end}
      onLostPointerCapture={end}
      onDoubleClick={() => {
        setWidth(DEFAULT_WIDTH);
        save(DEFAULT_WIDTH);
      }}
      onKeyDown={(e) => {
        const step = e.shiftKey ? 64 : 16;
        const next = e.key === 'ArrowLeft' ? width + step : e.key === 'ArrowRight' ? width - step : e.key === 'Home' ? DEFAULT_WIDTH : null;
        if (next === null) return;
        e.preventDefault();
        setWidth(next);
        save(next);
      }}
    >
      <div className="resize-line pointer-events-none absolute top-1/2 left-[2.5px] h-14 w-[3px] -translate-y-1/2 rounded-full" />
    </div>
  );
}

/** 画布上面放切换按钮、下面放缩放按钮的高度 */
const TOP = 50;
const BOTTOM = 48;
const NO_PENDING: Record<string, boolean> = {};
const NONE: ReadonlySet<string> = new Set();
/** 在列表里关掉的项，在菜单上划掉后留多久再收起：够看清是哪一行 */
const FADE_MS = 700;

export function Preview() {
  const { ...size } = usePreviewWidth();
  const [card, setCard] = useState(0);
  return (
    <aside className="relative flex-none" style={{ width: size.width }} aria-label={t('实时预览')}>
      <ResizeHandle {...size} />
      <div className="well absolute inset-0 overflow-hidden">
        <Stage height={card} />
        <Inspector onHeight={setCard} />
      </div>
    </aside>
  );
}

/** height：底部详情卡片的高度，没有打开时为 0 */
function Stage({ height }: { height: number }) {
  // 卡片关掉后要晚一步才报 0。换页时等它的话，新的菜单会先按有卡片摆好，再自己滑一下
  const open = useStore((s) => !!s.details);
  const card = open ? height : 0;
  const scan = useStore((s) => s.scan);
  const scene = useStore((s) => s.scene);
  const pending = useStore((s) => s.pending);
  const pendingClassic = useStore((s) => s.pendingClassic);
  const [tab, setTab] = useState<PreviewMode>('modern');
  const [held, setHeld] = useState(false);
  /**
   * 在菜单上点掉的项先留在原处，划掉，点一下就能放回去；鼠标离开菜单才真正收起。
   * 不然下面的行会马上顶上来，连着点两下就关错了。
   */
  const [ghosts, setGhosts] = useState(NONE);
  const leaveT = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(leaveT.current), []);
  /** 在列表里关掉的项：在菜单上划掉，过一会儿自己收起，让人看见少的是哪一行 */
  const [fading, setFading] = useState(NONE);
  useEffect(() => {
    if (!fading.size) return;
    const timer = window.setTimeout(() => setFading(NONE), FADE_MS);
    return () => window.clearTimeout(timer);
  }, [fading]);

  const win11 = scan?.os.win11 ?? true;
  const build = scan?.os.build ?? LABELED_BUILD;
  const classicDefault = win11 && (pendingClassic ?? scan?.classicMenu ?? false);
  // “新建”“发送到”预览的是子菜单本身，没有两级之分
  const sub = isSubmenuScene(scene);
  // Win11 才分一级菜单和“显示更多选项”；设成默认显示经典菜单后就只剩经典菜单
  const twoLevel = win11 && !classicDefault && !sub;
  // 2026 年 11 月的新版菜单里没有“显示更多选项”，经典菜单只能按住 Shift 右键打开，所以一直带着 Shift 才有的命令
  const viaShift = twoLevel && !!scan?.newMenu;
  const shift = viaShift || held;
  // 按住 Shift 右键会直接打开经典菜单。“新建”在 Win11 新菜单里也是新样式；“发送到”只在经典菜单里有
  const mode: PreviewMode = sub ? (scene === 'new' && win11 && !classicDefault ? 'modern' : 'classic') : twoLevel && (viaShift || !held) ? tab : 'classic';
  const place = SCENES.find((s) => s.id === scene)!;
  const sample = place.sample;
  const sampleImg = sampleIcon(scene, scan);
  const ext = sampleExt(sample);
  const items = scan?.items;
  const phone = scan?.phoneScenes;
  const ai = scan?.aiActions;
  const classic = scan?.classicRows;
  const classicOff = scan?.classicOff;
  const opts: PreviewOpts = useMemo(() => ({ win11: twoLevel, newMenu: viaShift, shift, ext, build, phone, ai, classic, classicOff }), [twoLevel, viaShift, shift, ext, build, phone, ai, classic, classicOff]);
  const struck = useMemo(() => (fading.size ? new Set([...ghosts, ...fading]) : ghosts), [ghosts, fading]);
  const shown = useMemo(() => (struck.size ? Object.fromEntries(Object.entries(pending).filter(([id, on]) => on || !struck.has(id))) : pending), [pending, struck]);
  const icons = useMemo(() => ({ ...opts, guess: guessIcon, icon: (i: Parameters<typeof itemIcon>[0]) => itemIcon(i, true), folder: scan?.folderIcon, desktop: scan?.desktop, open: scan?.openIcons }), [opts, scan?.folderIcon, scan?.desktop, scan?.openIcons]);
  const drawIn = useCallback((m: PreviewMode, p: Record<string, boolean>) => buildPreview(scene, m, items ?? [], p, icons), [scene, items, icons]);
  const draw = useCallback((p: Record<string, boolean>) => drawIn(mode, p), [drawIn, mode]);
  const childrenOf = useCallback((row: PreviewRow) => childRows(row, mode, items ?? [], shown, icons), [mode, items, shown, icons]);
  const rows = useMemo(() => draw(shown), [draw, shown]);
  // 菜单现在有几行、比没改之前多了还是少了几行
  const count = useMemo(() => countRows(shown === pending ? rows : draw(pending)), [draw, rows, shown, pending]);
  const delta = useMemo(() => count - countRows(draw(NO_PENDING)), [draw, count]);
  // 没应用的改动也影响另一种菜单时，在那个标签上点一个点，不然不知道要去看
  const other: PreviewMode = mode === 'modern' ? 'classic' : 'modern';
  const otherChanged = useMemo(() => {
    if (!twoLevel) return false;
    const before = idsIn(drawIn(other, NO_PENDING));
    const after = idsIn(drawIn(other, pending));
    return before.size !== after.size || [...after].some((id) => !before.has(id));
  }, [twoLevel, drawIn, other, pending]);
  const hidden = useMemo(() => hiddenByType(scene, mode, items ?? [], pending, opts), [scene, mode, items, pending, opts]);
  // Windows 自己的项在某些位置本来就没有（比如本地文件夹上的“始终脱机可用”），不用特别说明
  const byApp = useMemo(() => hiddenByApp(scene, mode, items ?? [], pending, opts).filter((i) => !i.source.system), [scene, mode, items, pending, opts]);
  const extended = useMemo(() => extendedItems(scene, items ?? [], pending), [scene, items, pending]);

  const settleRows = () => {
    setGhosts(NONE);
    setFading(NONE);
  };
  const pickTab = (v: PreviewMode) => {
    settleRows();
    setTab(v);
    if (v === 'modern') setHeld(false);
  };
  const toggleShift = () => {
    settleRows();
    if (!held && twoLevel) setTab('classic');
    setHeld(!held);
  };

  // 列表里拨了开关：关掉的在菜单上划掉再收起；这种菜单里根本没有它、另一种里有，就切过去。
  // 在渲染时比较，新旧两份菜单之间不会先闪一下“已经没了”的样子
  const [seen, setSeen] = useState({ scene, items, pending });
  if (seen.scene !== scene || seen.items !== items || seen.pending !== pending) {
    setSeen({ scene, items, pending });
    const was = new Map(seen.items?.map((i) => [i.id, seen.pending[i.id] ?? i.enabled]));
    const flipped = (items ?? []).filter((i) => was.has(i.id) && was.get(i.id) !== (pending[i.id] ?? i.enabled) && !ghosts.has(i.id));
    const visible = (m: PreviewMode) => {
      const old = idsIn(drawIn(m, seen.pending));
      const now = idsIn(drawIn(m, pending));
      return flipped.filter((i) => old.has(i.id) !== now.has(i.id));
    };
    const moved = seen.scene !== scene;
    let hit = flipped.length ? visible(mode) : [];
    if (flipped.length && !hit.length && twoLevel && (viaShift || !held)) {
      hit = visible(other);
      if (hit.length) {
        setTab(other);
        setGhosts(NONE);
      }
    }
    // 只划掉还没应用的：应用、撤销、重新扫描以后就是实际的样子了
    // 行数没少的不划：同一行还有另一项撑着，关掉一个换成另一个
    const shorter = (m: PreviewMode) => countRows(drawIn(m, pending)) < countRows(drawIn(m, seen.pending));
    const off = hit.length && (shorter(mode) || shorter(other)) ? hit.filter((i) => pending[i.id] === false).map((i) => i.id) : [];
    if (moved) setGhosts(NONE);
    if (off.length || moved) setFading(off.length ? new Set(off) : NONE);
  }

  // 从列表选中了一项，它只在另一种菜单里：把预览切过去，不然看不到它在哪
  const details = useStore((s) => s.details);
  const here = !details || rows.some((r) => holds(r, details));
  useEffect(() => {
    if (!details || here || !twoLevel || (held && !viaShift)) return;
    const it = items?.find((i) => i.id === details);
    // 不在这个位置的项（在子菜单里点开了“新建”“发送到”里的一项）切过去也看不到
    if (!it || (it.extended && !viaShift) || !(pending[it.id] ?? it.enabled) || !inPage(it, scene)) return;
    if (it.layer === 'classic' && tab === 'modern') setTab('classic');
    else if (it.layer === 'modern' && tab === 'classic') setTab('modern');
    // 只在换选中项时判断一次：之后用户自己切换预览，不再替他切回来
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [details]);

  const quick = mode === 'modern' && hasQuickBar(scene);
  // 24H2 起图标下面带文字
  const labeled = build >= LABELED_BUILD;
  const quickH = quick ? (labeled ? 56 : 40) : 0;
  // 选中的那一行在哪。关掉它以后也按它还在时算：在卡片上拨开关时，菜单留在原处，只有下面的行滑上来
  const picked = useMemo(() => (card && details ? rowSpan(draw({ ...shown, [details]: true }), ROW_H[mode], quickH, details) : null), [card, details, draw, shown, mode, quickH]);

  const about = [
    sub
      ? scene === 'new'
        ? t('右键桌面或文件夹空白处，指向“新建”时看到的列表。')
        : win11
          ? scan?.newMenu
            ? t('右键文件，指向“发送到”时看到的列表。Win11 里要按住 Shift 右键才有。')
            : t('右键文件，指向“发送到”时看到的列表。Win11 里在“显示更多选项”中。')
          : t('右键文件，指向“发送到”时看到的列表。')
      : held && !viaShift
        ? t('按住 Shift 右键时直接打开经典菜单，比平时多出 {n} 项。', { n: extended.length })
        : !win11
          ? t('这是 Windows 10 的右键菜单。')
          : classicDefault
            ? t('已设置为默认显示经典菜单：右键时直接出现这一页，Win11 打包扩展也放在这里。')
            : viaShift
              ? mode === 'modern'
                ? t('Windows 2026 年 11 月换上的新版右键菜单，按默认的排法画。你在 Windows 设置里另外调过的位置，这里看不出来。')
                : t('按住 Shift 右键看到的经典菜单。新版右键菜单里没有“显示更多选项”了。')
              : mode === 'modern'
                ? t('右键后直接看到的 Win11 菜单。')
                : t('点“显示更多选项”之后的经典菜单。'),
    t('点菜单里的一项看详情，点它右边的叉就关掉；带 › 的停一下就展开。'),
    hidden.length > 0 && t('这里按 {ext} 文件预览，另有 {n} 项只对别的文件类型出现，比如「{name}」。', { ext, n: hidden.length, name: hidden[0].name }),
    byApp.length === 1 && t('「{name}」被应用自己隐藏了，右键时不会出现。', { name: byApp[0].name }),
    byApp.length > 1 && t('另有 {n} 项被应用自己隐藏了，右键时不会出现，比如「{name}」。', { n: byApp.length, name: byApp[0].name }),
  ]
    .filter(Boolean)
    .join('\n');

  return (
    <>
      <PreviewCanvas
        fitKey={scene}
        turnKey={mode}
        corner={CORNER}
        pinned={scan && <Sample name={sample} img={sampleImg} icon={place.icon} />}
        inset={{ top: TOP, bottom: card ? card + 20 : BOTTOM }}
        focusY={picked ? CORNER.y + picked.y + picked.height / 2 : undefined}
        overlay={
          !sub &&
          !viaShift &&
          (extended.length > 0 || held) && (
            <button type="button" aria-pressed={held} onClick={toggleShift} className="shift-chip absolute right-3 bottom-3 flex h-7 items-center gap-1.5 rounded-full pr-2.5 pl-1.5 text-[12px]">
              <span className="kbd">Shift</span>
              {t('按住右键')}
            </button>
          )
        }
      >
        {/* 扫描结果到了再画菜单。不然会先画出没有软件项的短菜单，软件项进来后菜单变长，画布就会跟着缩一下 */}
        {scan && (
          <motion.div className="relative" style={{ padding: `${CORNER.y}px 16px 8px ${CORNER.x}px` }} initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.2) }}>
            <Menu
              // 换个位置看是换了一份菜单，整张直接换掉。同一个位置的 Win11 菜单和“显示更多选项”是同一份菜单展开、收起，
              // 要留着同一个 Menu：底和行才会从原来的样子滑过去
              key={scene}
              rows={rows}
              mode={mode}
              quick={quick ? quickBar(scene) : null}
              labeled={labeled}
              quickH={quickH}
              floor={card}
              ghosts={struck}
              childrenOf={childrenOf}
              onOff={(id) => setGhosts((g) => new Set(g).add(id))}
              onEnter={() => window.clearTimeout(leaveT.current)}
              onLeave={() => {
                window.clearTimeout(leaveT.current);
                leaveT.current = window.setTimeout(() => setGhosts((g) => (g.size ? NONE : g)), 260);
              }}
            />
          </motion.div>
        )}
      </PreviewCanvas>

      <div className="canvas-head pointer-events-none absolute inset-x-0 top-0 z-10 flex h-14 items-start gap-2 px-3 pt-3 leading-[30px]">
        {twoLevel ? (
          <div className="canvas-tabs pointer-events-auto rounded-full">
            <Segmented
              label={t('预览哪一种菜单')}
              value={mode}
              onChange={pickTab}
              options={[
                { value: 'modern', label: t('Win11 菜单'), dot: otherChanged && mode === 'classic' },
                { value: 'classic', label: viaShift ? t('经典菜单') : t('显示更多选项'), dot: otherChanged && mode === 'modern' },
              ]}
            />
          </div>
        ) : (
          <span className="px-1 font-semibold">{sub ? place.title : win11 ? t('默认经典菜单') : t('右键菜单')}</span>
        )}
        <span className="flex-1" />
        {scan && (
          <span className="pointer-events-auto flex h-[30px] items-center gap-1 text-[12px] leading-[1.4]" style={{ color: 'var(--sub)' }}>
            <AnimatePresence key={`${scene}:delta`} initial={false}>
              {delta !== 0 && (
                <motion.span
                  key="delta"
                  className="tabular mr-1 rounded-[5px] px-1.5 py-[3px] text-[11px] leading-none font-medium"
                  style={delta < 0 ? { background: 'var(--on-soft)', color: 'var(--on-soft-text)' } : { background: 'var(--accent-soft)', color: 'var(--text)' }}
                  initial={{ opacity: 0, scale: 0.7 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.7 }}
                  transition={{ ...spring.move, opacity: fade(0.16) }}
                >
                  {delta < 0 ? `−${-delta}` : `+${delta}`}
                </motion.span>
              )}
            </AnimatePresence>
            {/* 数字只在同一个位置里滚动，换个位置就直接换掉 */}
            <Counter key={scene} value={count} className="font-medium" />
            <span>{t('行', { n: count })}</span>
            <Tooltip wide label={about}>
              <span tabIndex={0} role="img" aria-label={about} className="icon-btn flex h-6 w-6 items-center justify-center rounded-md">
                <Icon name="info" size={14} strokeWidth={1.9} />
              </span>
            </Tooltip>
          </span>
        )}
      </div>
    </>
  );
}

const ROW_H: Record<PreviewMode, number> = { modern: 30, classic: 28 };
const SEP_H = 9;

/** 菜单左上角在画布内容里的位置：左边留给被右键的图标，上边比图标矮一截 */
const CORNER = { x: 90, y: 20 };

/**
 * 被右键的图标和名字。换个位置看时在原地换掉，都以同一点居中，和菜单、列表同一刻换好，不会跳。
 */
function Sample({ name, img, icon }: { name: string; img?: string; icon: IconName }) {
  return (
    <motion.div className="relative" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.2) }}>
      <div data-sample className="absolute top-2 left-3 flex w-[72px] flex-col items-center gap-1">
        <div className="flex h-10 w-11 items-center justify-center">
          {img ? (
            <img src={img} alt="" width={32} height={32} draggable={false} decoding="sync" />
          ) : (
            <div className="flex h-10 w-8 items-center justify-center rounded-[5px]" style={{ background: 'var(--panel)', boxShadow: 'var(--lift)', color: 'var(--faint)' }}>
              <Icon name={icon} size={17} />
            </div>
          )}
        </div>
        <div className="rounded-[4px] px-[5px] py-px text-[11px] whitespace-nowrap" style={{ background: 'var(--accent)', color: 'var(--on-accent)' }}>
          {name}
        </div>
      </div>
    </motion.div>
  );
}

/** 一项在菜单里占的那一段（从菜单上边算起）。一项可能连着占好几行，挨着的算在一起 */
function rowSpan(rows: PreviewRow[], h: number, quickH: number, id: string | null) {
  if (!id) return null;
  let y = 6 + quickH;
  let from = -1;
  let to = -1;
  for (const r of rows) {
    const rh = r.type === 'sep' ? SEP_H : h;
    if (holds(r, id)) {
      if (from < 0) from = y;
      to = y + rh;
    } else if (from >= 0) break;
    y += rh;
  }
  return from < 0 ? null : { y: from, height: to - from };
}

type QuickBar = ReturnType<typeof quickBar> | null;

interface MenuProps {
  rows: PreviewRow[];
  mode: PreviewMode;
  /** 上面那排图标，没有时为 null */
  quick: QuickBar;
  labeled: boolean;
  /** 上面那排图标的高度，没有时为 0 */
  quickH: number;
  /** 底部被详情卡片盖住多高，子菜单要让开 */
  floor: number;
  ghosts: ReadonlySet<string>;
  /** 一行展开后的子菜单，没有时为 null */
  childrenOf: (row: PreviewRow) => PreviewRow[] | null;
  onOff: (id: string) => void;
  onEnter: () => void;
  onLeave: () => void;
}

const MENU_W = 268;
/** 子菜单至少这么宽；字长的按最长的一行加宽，和 Windows 一样不截断，但不超过上限 */
const FLYOUT_W = { min: 226, max: 320 };
/** 菜单上下的内边距加边框 */
const MENU_PAD = 14;
/** 鼠标在一行上停这么久才展开子菜单：只是路过的不展开 */
const OPEN_MS = 140;
/** 离开后多等一会儿再收：斜着移过去会先经过别的行 */
const CLOSE_MS = 240;
/** 从列表里选中一项后，等这么久再展开它所在的子菜单 */
const AUTO_MS = 320;

const rowsHeight = (rows: PreviewRow[], h: number) => rows.reduce((n, r) => n + (r.type === 'sep' ? SEP_H : h), 0);

let ruler: CanvasRenderingContext2D | null | undefined;
function textWidth(text: string, size: number) {
  ruler ??= document.createElement('canvas').getContext('2d');
  if (!ruler) return 0;
  ruler.font = `${size}px ${getComputedStyle(document.body).fontFamily}`;
  return ruler.measureText(text).width;
}

/** 子菜单要多宽才放得下每一行。每行是：两边留白 34，勾选的一列 24，图标 26，文字，间隔 10 加快捷键 */
function flyoutWidth(rows: PreviewRow[]) {
  const marks = rows.some((r) => r.type === 'item' && r.mark);
  const icons = rows.some((r) => r.type === 'item' && (r.icon || r.img));
  const need = rows.map((r) => (r.type === 'sep' ? 0 : textWidth(r.label, 13) + (r.hint ? 10 + textWidth(r.hint, 11) : 0)));
  return Math.min(FLYOUT_W.max, Math.max(FLYOUT_W.min, Math.ceil(34 + (marks ? 24 : 0) + (icons ? 26 : 0) + Math.max(0, ...need)) + 2));
}

/** 某一行在菜单里的位置（从菜单上边算起） */
function rowAt(rows: PreviewRow[], h: number, quickH: number, key: string) {
  let y = 6 + quickH;
  for (const r of rows) {
    const rh = r.type === 'sep' ? SEP_H : h;
    if (r.key === key) return { y, height: rh };
    y += rh;
  }
  return null;
}

/** 还原出来的右键菜单。能开关的项可以直接点：点一下看详情，点右边的叉关掉；带 › 的停一下就展开 */
function Menu({ rows, mode, quick, labeled, quickH, floor, ghosts, childrenOf, onOff, onEnter, onLeave }: MenuProps) {
  const h = ROW_H[mode];
  const radius = mode === 'modern' ? 10 : 8;
  const box = useRef<HTMLDivElement>(null);
  const timer = useRef<number | undefined>(undefined);
  const [open, setOpen] = useState<({ key: string; w: number } & Flyout) | null>(null);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  // 菜单展开、收起时行都换了位置，开着的子菜单先收掉，不然会留在原来那一行旁边
  const [shownMode, setShownMode] = useState(mode);
  if (shownMode !== mode) {
    setShownMode(mode);
    setOpen(null);
  }

  const native = useStore((s) => s.scan?.menuIcons);
  // 这排图标收起时要淡出，所以留着上一次的
  const lastBar = useRef(quick);
  if (quick) lastBar.current = quick;
  const bar = quick ?? lastBar.current;

  const parent = open ? rows.find((r) => r.key === open.key) : undefined;
  const kids = parent ? childrenOf(parent) : null;

  const show = (row: PreviewRow) => {
    const el = box.current;
    const stage = el?.closest('.preview-canvas')?.getBoundingClientRect();
    const at = rowAt(rows, h, quickH, row.key);
    const list = childrenOf(row);
    if (!el || !stage || !at || !list) return setOpen(null);
    // 画布可能缩放过：换算成菜单自己的坐标
    const r = el.getBoundingClientRect();
    const s = r.width / el.offsetWidth;
    const view = { left: (stage.left - r.left) / s, right: (stage.right - r.left) / s, top: (stage.top + TOP - r.top) / s, bottom: (stage.bottom - floor - r.top) / s };
    const w = flyoutWidth(list);
    setOpen({ key: row.key, w, ...placeFlyout(view, at, MENU_W, { w, h: rowsHeight(list, h) + MENU_PAD }) });
  };
  const later = (ms: number, fn: () => void) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(fn, ms);
  };
  // 正在看详情的、刚在列表里关掉的项收在子菜单里：替用户展开，不然看不到它
  const details = useStore((s) => s.details);
  const inside = rows.find((r) => r.type === 'item' && r.nested?.some((n) => (details && holds(n, details)) || [...ghosts].some((id) => holds(n, id))));
  // 计时器到点时按最新的菜单和卡片高度来量，不用设计时器那一刻的
  const latest = useRef(() => {});
  latest.current = () => (inside ? show(inside) : setOpen(null));
  const settle = () => latest.current();
  useEffect(() => {
    if (!inside) return;
    // 等画布给详情卡片让好位置再量
    later(AUTO_MS, settle);
    return () => later(CLOSE_MS, settle);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inside?.key, floor, mode]);
  /** 鼠标到了一行上：它有子菜单就展开，没有就收起已经展开的 */
  const onRow = (row: PreviewRow) => {
    if (open?.key === row.key) return window.clearTimeout(timer.current);
    if (childrenOf(row)) later(open ? CLOSE_MS : OPEN_MS, () => show(row));
    else if (open) later(CLOSE_MS, settle);
    else window.clearTimeout(timer.current);
  };

  return (
    <div
      ref={box}
      className="relative"
      style={{ width: MENU_W }}
      onPointerEnter={onEnter}
      onPointerLeave={() => {
        onLeave();
        later(CLOSE_MS, settle);
      }}
    >
      <Rows rows={rows} h={h} quickH={quickH} radius={radius} ghosts={ghosts} openKey={kids ? open?.key : undefined} onOff={onOff} onRow={onRow} onPick={(row) => childrenOf(row) && show(row)}>
        <motion.div className="absolute inset-x-0 top-1.5" initial={false} animate={{ opacity: quick ? 1 : 0 }} transition={fade(0.24)} aria-hidden={!quick || undefined}>
          {/* 每格一样宽，从左边排起，中间有竖线：和 Windows 一样，磁盘只有两格时也靠左 */}
          <div className={`flex items-center px-1.5 ${labeled ? 'h-[52px]' : 'h-9'}`} style={{ borderBottom: '1px solid var(--menu-border)' }}>
            {bar?.map((q) =>
              labeled ? (
                <div key={q.label} className="quick-cell flex h-9 max-w-[62px] flex-1 flex-col items-center justify-center gap-[5px]">
                  <SysIcon pic={native?.[q.native]} icon={q.icon} />
                  <span className="max-w-full truncate text-[11px] leading-none">{q.label}</span>
                </div>
              ) : (
                <div key={q.label} aria-label={q.label} className="flex h-[30px] max-w-[46px] flex-1 items-center justify-center">
                  <SysIcon pic={native?.[q.native]} icon={q.icon} />
                </div>
              ),
            )}
          </div>
        </motion.div>
      </Rows>
      <AnimatePresence>
        {open && kids && (
          <motion.div
            key={open.key}
            className="absolute z-10"
            style={{ width: open.w, left: open.x, top: open.y, transformOrigin: open.origin }}
            initial={{ opacity: 0, transform: away(0, 0.9) }}
            animate={{ opacity: 1, transform: pose(0), transition: { transform: spring.pop, opacity: fade(0.14) } }}
            exit={{ opacity: 0, transform: away(0, 0.96), transition: fade(0.12) }}
            onPointerEnter={() => window.clearTimeout(timer.current)}
          >
            <Rows rows={kids} h={h} quickH={0} radius={radius} solid ghosts={ghosts} onOff={onOff} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

interface RowsProps {
  rows: PreviewRow[];
  h: number;
  quickH: number;
  radius: number;
  /** 压在主菜单上的子菜单：底不能透 */
  solid?: boolean;
  ghosts: ReadonlySet<string>;
  /** 子菜单正展开着的那一行 */
  openKey?: string;
  onOff: (id: string) => void;
  onRow?: (row: PreviewRow) => void;
  onPick?: (row: PreviewRow) => void;
  children?: React.ReactNode;
}

/**
 * 菜单的底、里面的行，和在行之间滑动的高亮块。
 * 高度一开始就是变完以后的，行按算好的位置摆；少一行时，底和下面的行用同一条弹簧曲线滑过去（.menu-face、.menu-slide）。
 * 以前是让那一行的高度慢慢变成 0：每一帧都要重新排版，外面的画布也每一帧跟着重新缩放，看着就是一顿一顿的。
 */
function Rows({ rows, h, quickH, radius, solid, ghosts, openKey, onOff, onRow, onPick, children }: RowsProps) {
  const hover = useStore((s) => s.hover);
  const details = useStore((s) => s.details);
  const pending = useStore((s) => s.pending);
  /** 指着的行是 Windows 自己的（不在列表里）时也要亮 */
  const [over, setOver] = useState<string | null>(null);

  // 高亮块在行之间滑动，所以自己算它该在哪：指着的那一项优先，其次是展开了子菜单的，再其次是选中的
  const span = rowSpan(rows, h, quickH, hover) ?? (over ? rowAt(rows, h, quickH, over) : null) ?? (openKey ? rowAt(rows, h, quickH, openKey) : null) ?? rowSpan(rows, h, quickH, details);
  const lastSpan = useRef(span);
  if (span) lastSpan.current = span;
  // 子菜单里一个图标都没有时，不留图标的位置
  const bare = !onRow && rows.every((r) => r.type === 'sep' || (!r.icon && !r.img));
  // 有能勾选的行时，图标左边留一列放圆点和对勾
  const marks = rows.some((r) => r.type === 'item' && r.mark);

  // 快捷键和 Windows 一样排成一列，左边对齐
  const hintW = useMemo(() => Math.ceil(Math.max(0, ...rows.map((r) => (r.type === 'item' && r.hint && r.hint !== '›' ? textWidth(r.hint, 11) : 0)))), [rows]);

  let y = 6 + quickH;
  const placed = rows.map((row) => {
    const top = y;
    y += row.type === 'sep' ? SEP_H : h;
    return { row, top };
  });
  const height = y + 6 + 2;

  return (
    <div className="relative" style={{ height }} onPointerLeave={() => setOver(null)}>
      <div aria-hidden="true" className="menu-face absolute inset-x-0 top-0" data-solid={solid} style={{ height, borderRadius: radius }} />
      {/* 跟着底一起变高变矮，超出去的裁掉：展开时，下面的行不会先浮在菜单外面 */}
      <div className="menu-clip absolute inset-x-px top-px" style={{ height: height - 2, borderRadius: radius - 1 }}>
        <div
          aria-hidden="true"
          className="menu-slide menu-glow pointer-events-none absolute inset-x-1.5 top-0 rounded-md"
          style={{ ...(lastSpan.current ? { transform: pose(lastSpan.current.y), height: lastSpan.current.height } : { height: h }), opacity: span ? 1 : 0, background: 'var(--hover-strong)', boxShadow: hover || over || openKey ? 'none' : 'inset 0 0 0 1px var(--border-strong)' }}
        />
        {children}
        <AnimatePresence initial={false}>
          {placed.map(({ row: r, top }) => (
            <Row
              key={r.key}
              row={r}
              y={top}
              h={h}
              bare={bare}
              marks={marks}
              hintW={hintW}
              ghost={r.type === 'item' && !!r.item && ghosts.has(r.item.id) && pending[r.item.id] === false}
              onOff={onOff}
              onOver={() => {
                setOver(r.type === 'item' && !r.item ? r.key : null);
                onRow?.(r);
              }}
              onPick={onPick && (() => onPick(r))}
            />
          ))}
        </AnimatePresence>
      </div>
    </div>
  );
}

/**
 * Windows 自己那些行的图标：有这台电脑上的真图标就用它，没有就用自己画的。
 * 深色、浅色两份都放着，由 styles.css 按主题留一份，换主题时和别的颜色同一刻换。
 */
function SysIcon({ pic, icon }: { pic?: MenuIcon; icon: IconName }) {
  if (!pic) return <Icon name={icon} size={16} />;
  return (
    <>
      <img src={pic.light} alt="" width={16} height={16} className="sys-icon flex-none" data-for="light" draggable={false} decoding="sync" />
      <img src={pic.dark} alt="" width={16} height={16} className="sys-icon flex-none" data-for="dark" draggable={false} decoding="sync" />
    </>
  );
}

function Row({ row, y, h, bare, marks, hintW, ghost, onOff, onOver, onPick }: { row: PreviewRow; y: number; h: number; bare: boolean; marks: boolean; hintW: number; ghost: boolean; onOff: (id: string) => void; onOver: () => void; onPick?: () => void }) {
  const setHover = useStore((s) => s.setHover);
  const item = row.type === 'item' ? row.item : undefined;
  const live = !!item && !item.locked;
  const pic = useStore((s) => (row.type === 'item' && row.icon && row.native ? s.scan?.menuIcons?.[row.native] : undefined));

  const select = () => {
    // Windows 自己的项没有详情，点它就是展开子菜单
    if (!item) return onPick?.();
    const s = useStore.getState();
    if (s.details === item.id) s.setDetails(null);
    // 列表这一页有它就滚过去；没有（比如在子菜单里点的）就只打开详情
    else if (inPage(item, s.page)) s.focusItem(item.id);
    else s.setDetails(item.id);
  };

  return (
    <motion.div
      className="menu-slide absolute inset-x-1.5 top-0"
      style={{ transform: pose(y) }}
      // 新的一行等下面的让开一点再出现，走的一行在下面的滑上来之前就淡掉，字不会叠在一起
      initial={{ opacity: 0 }}
      animate={{ opacity: 1, transition: fade(0.24, 0.08) }}
      exit={{ opacity: 0, transition: fade(0.14) }}
    >
      {row.type === 'sep' ? (
        <div className="-mx-1.5 my-1 h-px" style={{ background: 'var(--menu-border)' }} />
      ) : (
        <div
          className="menu-row relative flex items-center gap-2.5 rounded-md px-2.5"
          data-live={!!item}
          data-ghost={ghost}
          style={{ height: h }}
          onClick={select}
          onPointerEnter={() => {
            setHover(item?.id ?? null);
            onOver();
          }}
          onPointerLeave={() => setHover(null)}
        >
          {marks && (
            <span className="flex w-3.5 flex-none justify-center" style={{ color: 'var(--sub)' }}>
              {row.mark === 'dot' && <span className="h-1 w-1 rounded-full bg-current" />}
              {row.mark === 'check' && <Icon name="check" size={13} strokeWidth={2} />}
            </span>
          )}
          {!bare && (
            <span data-pic style={{ color: 'var(--sub)', opacity: ghost ? 0.4 : 1, transition: 'opacity .24s var(--ease-out)' }}>
              {row.img && !pic ? <AppImg src={row.img} size={16} /> : row.icon ? <SysIcon pic={pic} icon={row.icon} /> : <span className="block w-4" />}
            </span>
          )}
          <span className="flex min-w-0 flex-1 items-center gap-1.5">
            <span className="strike truncate" data-on={ghost} style={{ color: ghost ? 'var(--faint)' : 'var(--text)', transition: 'color .24s var(--ease-out), background-size .42s var(--ease-out)' }}>
              {row.label}
            </span>
            {row.changed && !ghost && <span className="h-1.5 w-1.5 flex-none rounded-full" style={{ background: 'var(--warning)' }} />}
          </span>
          {row.hint && (
            <span className={`flex-none text-[11px] ${live ? 'menu-hint' : ''}`} style={{ color: 'var(--faint)', minWidth: row.hint === '›' ? undefined : hintW, transition: 'opacity .14s var(--ease-out)' }}>
              {row.hint === '›' ? <Icon name="chevron" size={13} /> : row.hint}
            </span>
          )}
          {live && (
            <button
              type="button"
              tabIndex={-1}
              aria-label={ghost ? t('放回「{name}」', { name: row.label }) : t('关闭「{name}」', { name: row.label })}
              className="menu-off absolute top-1/2 right-1.5 -mt-[10px] flex h-5 w-5 items-center justify-center rounded-[5px]"
              onClick={(e) => {
                e.stopPropagation();
                const s = useStore.getState();
                const on = s.pending[item.id] ?? item.enabled;
                const all = [item, ...((row.type === 'item' && row.twins) || [])];
                if (on) for (const i of all) onOff(i.id);
                s.setMany(all, !on);
              }}
            >
              <Icon name={ghost ? 'undo' : 'close'} size={12} strokeWidth={2.2} />
            </button>
          )}
        </div>
      )}
    </motion.div>
  );
}

/** 示例对象在资源管理器里的样子：“新建”是在桌面空白处右键，“发送到”是右键 报告.docx */
function sampleIcon(scene: Scene, scan: ScanResult | null): string | undefined {
  if (!scan) return undefined;
  const of: Scene = scene === 'new' ? 'background' : scene === 'sendTo' ? 'file' : scene;
  if (of === 'folder') return scan.folderIcon ?? undefined;
  return scan.sampleIcons?.[of];
}
