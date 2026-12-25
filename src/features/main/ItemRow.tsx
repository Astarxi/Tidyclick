import { AnimatePresence, motion } from 'motion/react';
import { memo } from 'react';
import { Icon } from '../../components/Icon';
import { Switch } from '../../components/Switch';
import { ItemGlyph, itemIcon } from '../../components/Tiles';
import { Tooltip } from '../../components/Tooltip';
import { costText, scenesList, typesText, whereText, relTime, SLOW_MS } from '../../lib/format';
import { away, fade, pose, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import { closedItems } from '../../lib/closed';
import type { MenuItem, Page, Scene } from '../../lib/types';
import { t, tr } from '../../lib/i18n';
import { alsoInWin11Menu } from './previewModel';

interface Props {
  item: MenuItem;
  page: Page;
  /** solo：这个软件只有这一项，图标和软件名都写在这一行；child：排在软件标题下面 */
  as: 'solo' | 'child';
  showPill: boolean;
  /** 同组有同名项时，写在名字后面的区别 */
  hint?: string;
  /** 正在筛选的文字，匹配的部分标出来 */
  query?: string;
}

/** 一行菜单项。只订阅自己那一项的状态，拨一个开关不会让整张列表重画 */
export const ItemRow = memo(function ItemRow({ item, page, as, showPill, hint, query }: Props) {
  const p = useStore((s) => s.pending[item.id] as boolean | undefined);
  const selected = useStore((s) => s.details === item.id);
  const hovered = useStore((s) => s.hover === item.id);
  const toggle = useStore((s) => s.toggle);
  const setDetails = useStore((s) => s.setDetails);
  const setHover = useStore((s) => s.setHover);
  const on = p ?? item.enabled;
  const changed = p !== undefined;
  const solo = as === 'solo';
  const sourceName = tr(item.source.name);
  const longSource = solo && !item.source.system && !item.name.toLowerCase().includes(sourceName.toLowerCase());
  // 开关对整项生效：同时出现在好几个位置的，拨完告诉用户别处也会跟着变。只说别处，这一页的变化看得到
  const wide = page === 'image' && !item.scenes.includes('image');
  const elsewhere = [wide && t('所有文件'), scenesList(item.scenes.filter((s) => s !== page && !(wide && s === 'file')))].filter(Boolean).join(t('、'));
  const scope = !changed || !elsewhere ? null : page === 'all' ? (item.scenes.length > 1 ? t(on ? '开启后，{places}里都会出现' : '关闭后，{places}里都会隐藏', { places: elsewhere }) : null) : t(on ? '{places}里也会一起出现' : '{places}里也会一起隐藏', { places: elsewhere });
  // 这句话要紧，先把软件名让出来
  const showSource = longSource && !scope;
  // 在这里关掉过，后来又被软件更新、系统升级打开了
  const closed = useStore((s) => (item.enabled && !item.locked ? closedItems(s.history).get(item.id) : undefined));
  const meta = scope ?? metaText(item, on, page, closed);
  const own = solo || (itemIcon(item) && itemIcon(item) !== item.source.icon);

  return (
    <motion.div
      data-item={item.id}
      className="overflow-hidden"
      // 单独一行的跟着整组淡入（.group-in）；再从 0 长高的话，换一次页整张列表每一帧都要重新排版
      initial={as === 'child' ? { height: 0, opacity: 0 } : false}
      animate={{ height: 'auto', opacity: 1, transition: { height: spring.height, opacity: fade(0.24) } }}
      exit={{ height: 0, opacity: 0, transition: { height: spring.height, opacity: fade(0.16) } }}
    >
      <div
        className="row"
        style={{ height: solo ? 44 : 38 }}
        data-selected={selected}
        data-hover={hovered}
        onPointerEnter={() => setHover(item.id)}
        onPointerLeave={() => setHover(null)}
      >
        <button type="button" tabIndex={-1} aria-pressed={selected} aria-label={t('「{name}」的详情', { name: item.name })} className="row-main outline-none" onClick={() => setDetails(selected ? null : item.id)}>
          <span className="row-slot">{own && <ItemGlyph item={item} size={solo ? 22 : 16} on={on} />}</span>
          {/* 名字先占够自己的宽度，剩下的地方再给软件名和右边的说明，窗口窄时被截断的是它们 */}
          <span className="grid min-w-0 flex-1 items-baseline gap-x-2" style={{ gridTemplateColumns: 'minmax(0, max-content) minmax(0, 1fr)' }}>
            <span className={`truncate ${solo ? 'font-medium' : ''}`} style={{ color: on ? 'var(--text)' : 'var(--faint)', transition: 'color .24s var(--ease-out)' }}>
              <Mark text={item.name} query={query} />
              {hint && (
                <span className="font-normal" style={{ color: 'var(--faint)' }}>
                  {' · '}
                  {hint}
                </span>
              )}
            </span>
            {/* 从右往左排、只露一行：先放说明，软件名放得下才出现，不会两边都截成半截 */}
            <span className="flex h-[18px] min-w-0 flex-row-reverse flex-wrap gap-x-3 overflow-hidden text-[12px] leading-[18px]">
              <AnimatePresence mode="wait" initial={false}>
                {meta && (
                  <motion.span
                    key={scope ?? 'meta'}
                    className="max-w-full truncate text-right"
                    style={{ color: scope ? 'var(--text-2)' : 'var(--faint)' }}
                    initial={{ opacity: 0, transform: away(3) }}
                    animate={{ opacity: 1, transform: pose(0), transition: fade(0.22) }}
                    exit={{ opacity: 0, transform: away(-3), transition: fade(0.12) }}
                  >
                    {meta}
                  </motion.span>
                )}
              </AnimatePresence>
              {showSource && (
                <span className="mr-auto max-w-full truncate" style={{ color: 'var(--faint)' }}>
                  <Mark text={sourceName} query={query} />
                </span>
              )}
              {/* 什么都没写时也要有一个字：空的格子没有基线，左边的名字会往下掉几像素 */}
              {!meta && !showSource && <span aria-hidden="true">{'\u200b'}</span>}
            </span>
          </span>
        </button>
        {showPill && (item.layer === 'modern' || alsoInWin11Menu(item)) && <LayerPill />}
        {item.custom && <CustomPill />}
        <span className="relative flex flex-none pl-1">
          <AnimatePresence>{changed && <PendingDot />}</AnimatePresence>
          {item.locked ? (
            <Tooltip wide side="top" label={t('这是应用自带的，Windows 没有提供关闭它的方法；卸载这个应用才会消失')}>
              <span role="img" aria-label={t('不能单独关闭')} className="flex w-9 justify-center" style={{ color: 'var(--faint)' }}>
                <Icon name="lock" size={14} />
              </span>
            </Tooltip>
          ) : (
            <Switch checked={on} onChange={() => toggle(item)} label={item.name} />
          )}
        </span>
      </div>
    </motion.div>
  );
});

/** 开关左边的小圆点：拨过了，还没应用 */
export function PendingDot() {
  return (
    <motion.span
      role="img"
      aria-label={t('未应用')}
      className="absolute top-1/2 -left-[7px] -mt-[3px] h-1.5 w-1.5 rounded-full"
      style={{ background: 'var(--warning)' }}
      initial={{ transform: away(0, 0) }}
      animate={{ transform: pose(0) }}
      exit={{ transform: away(0, 0) }}
      transition={spring.move}
    />
  );
}

/** 只给 Win11 菜单里的项打标；没有标的都在“显示更多选项”（新版菜单里是按住 Shift 右键）里，不用每行都写一遍 */
function LayerPill() {
  const fresh = useStore((s) => !!s.scan?.newMenu);
  return (
    <Tooltip
      wide
      side="top"
      label={fresh ? t('出现在 Win11 右键菜单里，软件加的项一般收在“应用扩展”中。没有这个标记的，要按住 Shift 右键才看得到。') : t('直接出现在 Win11 右键菜单里。没有这个标记的，要点“显示更多选项”才看得到。')}
    >
      <span className="flex-none rounded-[5px] px-1.5 py-[3px] text-[11px] leading-none whitespace-nowrap" style={{ color: 'var(--sub)', boxShadow: 'inset 0 0 0 1px var(--border-strong)' }}>
        {fresh ? t('Win11 菜单') : t('一级菜单')}
      </span>
    </Tooltip>
  );
}

/** 在 Tidyclick 里添加的项 */
function CustomPill() {
  return (
    <span className="flex-none rounded-[5px] px-1.5 py-[3px] text-[11px] leading-none whitespace-nowrap" style={{ color: 'var(--accent-soft-text)', background: 'var(--accent-soft)' }}>
      {t('自己添加')}
    </span>
  );
}

/** 把匹配的部分标出来 */
function Mark({ text, query }: { text: string; query?: string }) {
  const q = query?.trim().toLowerCase();
  const at = q ? text.toLowerCase().indexOf(q) : -1;
  if (!q || at < 0) return text;
  return (
    <>
      {text.slice(0, at)}
      <mark className="hit">{text.slice(at, at + q.length)}</mark>
      {text.slice(at + q.length)}
    </>
  );
}

/** 行右边的一句说明，只写会影响判断的：没用了、被别处关了、只对某些文件出现……技术细节都在详情里 */
function metaText(item: MenuItem, on: boolean, page: Page, closed?: number) {
  const scene = page === 'all' ? null : page;
  return [
    item.missing && t('程序文件已经不在了'),
    item.foreign && !on && t('已被其他工具停用'),
    on && closed && t('{time} 关过，又被打开了', { time: relTime(closed) }),
    scene && appHiddenText(item, scene),
    item.id === 'new:.library-ms' && t('只在“库”文件夹里出现'),
    item.extended && t('按住 Shift 才显示'),
    on && (item.costMs ?? 0) >= SLOW_MS && t('让菜单多等约 {time}', { time: costText(item.costMs!) }),
    page === 'all' ? whereText(item.scenes, item.fileTypes) : typesText(item.fileTypes),
  ]
    .filter(Boolean)
    .join(' · ');
}

/** 应用自己在这里把它藏起来了：说明一下，免得以为是开关没起作用 */
function appHiddenText(item: MenuItem, scene: Scene) {
  if (!item.hiddenIn?.includes(scene)) return null;
  if (item.source.system) return t('Windows 在这里不显示它');
  // 对所有文件出现的项，右键图片时也会出现，扫描时也问过图片
  const where = item.scenes.includes('file') && !item.scenes.includes('image') ? [...item.scenes, 'image' as const] : item.scenes;
  if (where.every((s) => item.hiddenIn!.includes(s))) return t('应用自己隐藏了它，右键时不会出现');
  return scene === 'file' ? t('只在部分文件上出现，是应用自己决定的') : t('应用自己隐藏了它，这里不会出现');
}
