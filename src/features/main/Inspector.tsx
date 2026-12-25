import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { ScrollArea } from '../../components/ScrollArea';
import { Switch } from '../../components/Switch';
import { ItemGlyph } from '../../components/Tiles';
import { Tooltip } from '../../components/Tooltip';
import { api } from '../../lib/api';
import { costText, kindText, scenesList, SLOW_MS } from '../../lib/format';
import { useHeight } from '../../lib/hooks';
import { away, fade, pose, spring } from '../../lib/motion';
import { itemsById, useStore } from '../../lib/store';
import type { MenuItem } from '../../lib/types';
import { t, tr } from '../../lib/i18n';

/** Shell 扩展、打包扩展的 CLSID，从 id（shellex:{…} / pkg:{…}）里取 */
function clsidOf(item: MenuItem) {
  const m = /^(?:shellex|pkg):(\{?[0-9a-f-]{36}\}?)$/i.exec(item.id);
  return m ? `{${m[1].replace(/[{}]/g, '').toUpperCase()}}` : null;
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // 剪贴板接口不可用时退回到老办法
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
  }
}

/** 详情最多占多高，超过就在里面滚动 */
const MAX_BODY = 208;

/**
 * 选中一项后，从下面升起来的详情卡片。不盖住菜单、不挡住列表：
 * 菜单会缩到上面露出来的地方，接着点别的项，卡片里的内容跟着换。
 */
export function Inspector({ onHeight }: { onHeight?: (h: number) => void }) {
  const item = useStore((s) => (s.details ? itemsById(s.scan).get(s.details) : undefined));
  const id = useStore((s) => s.details);
  const setDetails = useStore((s) => s.setDetails);
  const content = useRef<HTMLDivElement>(null);
  const body = useHeight(content, [item?.id]);
  const open = !!item;
  const height = Math.min(MAX_BODY, body);

  useEffect(() => onHeight?.(open ? 58 + height : 0), [open, height, onHeight]);

  // 那一项在重新扫描后不见了（比如被删除），就取消选中
  useEffect(() => {
    if (id && !item && useStore.getState().status === 'ready') setDetails(null);
  }, [id, item, setDetails]);

  return (
    <AnimatePresence>
      {item && (
        <motion.section
          key="inspector"
          data-canvas-ui
          aria-label={t('「{name}」的详情', { name: item.name })}
          className="absolute inset-x-2 bottom-2 z-20 overflow-hidden rounded-[11px]"
          style={{ background: 'var(--panel-2)', boxShadow: 'var(--lift-2)' }}
          initial={{ transform: away(40), opacity: 0 }}
          animate={{ transform: pose(0), opacity: 1, transition: { transform: spring.page, opacity: fade(0.2) } }}
          exit={{ transform: away(32), opacity: 0, transition: { transform: spring.page, opacity: fade(0.14) } }}
        >
          <Head item={item} onClose={() => setDetails(null)} />
          <motion.div initial={false} animate={{ height }} transition={spring.height}>
            <ScrollArea className="h-full [--bar-bottom:9px]" viewportClassName="px-3.5">
              <div ref={content} className="pt-0.5 pb-3">
                <Body item={item} />
              </div>
            </ScrollArea>
          </motion.div>
        </motion.section>
      )}
    </AnimatePresence>
  );
}

function Head({ item, onClose }: { item: MenuItem; onClose: () => void }) {
  const on = useStore((s) => s.pending[item.id] ?? item.enabled);
  const toggle = useStore((s) => s.toggle);
  return (
    <div className="flex h-[58px] items-center gap-3 pr-2 pl-3.5">
      <ItemGlyph item={item} size={26} on={on} />
      <div className="min-w-0 flex-1">
        <div className="truncate font-semibold">{item.name}</div>
        <div className="truncate text-[12px]" style={{ color: 'var(--faint)' }}>
          {[...new Set([tr(item.source.name), tr(item.source.publisher)])].filter(Boolean).join(' · ')}
        </div>
      </div>
      {!item.locked && <Switch checked={on} onChange={() => toggle(item)} label={item.name} />}
      <button type="button" aria-label={t('关闭详情')} onClick={onClose} className="icon-btn flex h-7 w-7 flex-none items-center justify-center rounded-md">
        <Icon name="close" size={14} strokeWidth={2} />
      </button>
    </div>
  );
}

/** “技术信息”是展开还是收起，记住：查注册表的人每次都要看，多数人从来不看 */
const TECH_KEY = 'tidyclick.techInfo';
function useTech() {
  const [open, setOpen] = useState(() => {
    try {
      return localStorage.getItem(TECH_KEY) === 'true';
    } catch {
      return false;
    }
  });
  const flip = () => {
    setOpen(!open);
    try {
      localStorage.setItem(TECH_KEY, String(!open));
    } catch {
      // 存不下就只这次有效
    }
  };
  return [open, flip] as const;
}

function Body({ item }: { item: MenuItem }) {
  const removeCustom = useStore((s) => s.removeCustom);
  const setConfirm = useStore((s) => s.setConfirm);
  const showToast = useStore((s) => s.showToast);
  const clsid = clsidOf(item);
  const isFile = item.kind === 'sendTo';
  const [tech, flipTech] = useTech();
  const cost = item.costMs ?? null;
  const slow = cost !== null && cost >= SLOW_MS;
  const run = (p: Promise<unknown>) => p.catch((e: { message?: string }) => showToast({ text: e?.message ? tr(e.message) : String(e), tone: 'danger', duration: 6000 }));

  return (
    <>
      {item.missing && <Notice>{t('程序文件已经不在了，多半是软件卸载后留下的。')}</Notice>}
      {item.foreign && !item.enabled && <Notice>{t('已被其他工具停用')}</Notice>}
      <dl className="m-0 grid grid-cols-[fit-content(96px)_1fr] gap-x-4 gap-y-1.5 text-[12.5px] leading-5">
        <Field label={t('出现在')}>{scenesList(item.scenes) || '—'}</Field>
        {item.fileTypes.length > 0 && <Field label={t('文件类型')}>{item.fileTypes.join(t('、'))}</Field>}
        {!item.locked && <Field label={t('改动后')}>{[item.needsRestart ? t('重启资源管理器后生效') : t('马上生效'), item.needsAdmin && t('需要管理员权限')].filter(Boolean).join(' · ')}</Field>}
        {slow && <Field label={t('速度')}>{t('让菜单多等约 {time}', { time: costText(cost) })}</Field>}
      </dl>

      <button type="button" aria-expanded={tech} onClick={flipTech} className="btn-ghost -mx-2 mt-1.5 -mb-1 flex h-7 items-center gap-1 rounded-full px-2 text-[12px]" style={{ color: 'var(--sub)' }}>
        <Icon name="chevron" size={12} strokeWidth={2.2} style={{ transform: tech ? 'rotate(90deg)' : 'none', transition: 'transform .42s var(--spring-move)' }} />
        {t('技术信息')}
      </button>
      {/* 收起时内容先不占地方、原地淡掉，卡片的高度同时滑下来 */}
      <AnimatePresence initial={false} mode="popLayout">
        {tech && (
          <motion.div key="tech" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.24) }} exit={{ opacity: 0, transition: fade(0.16) }} className="pt-2">
            <dl className="m-0 grid grid-cols-[fit-content(96px)_1fr] gap-x-4 gap-y-1.5 text-[12.5px] leading-5">
              <Field label={t('类型')}>{kindText(item)}</Field>
              {item.rawName && <Field label={t('注册表里的名字')}>{item.rawName}</Field>}
              {cost !== null && !slow && <Field label={t('速度')}>{t('约 {time}，感觉不到', { time: costText(cost) })}</Field>}
            </dl>

            {item.detail && item.detail !== item.file && (
              <Code label={item.kind === 'staticVerb' ? t('命令') : t('说明')} value={tr(item.detail)}>
                <CopyButton text={item.detail} />
              </Code>
            )}
            {item.file && (
              <Code label={t('程序文件')} value={item.file}>
                <CopyButton text={item.file} />
                {!item.missing && <Action icon="folder" label={t('在文件夹中显示')} onClick={() => void run(api.revealPath(item.file!))} />}
              </Code>
            )}
            {clsid && (
              <Code label="CLSID" value={clsid}>
                <CopyButton text={clsid} />
              </Code>
            )}
            {item.locations.map((loc, i) => (
              <Code key={loc} label={i === 0 ? (isFile ? t('文件位置') : item.locations.length > 1 ? t('注册表位置（{n} 处）', { n: item.locations.length }) : t('注册表位置')) : ''} value={loc}>
                <CopyButton text={loc} />
                {isFile ? (
                  <Action icon="folder" label={t('在文件夹中显示')} onClick={() => void run(api.revealPath(loc))} />
                ) : (
                  <Action icon="open" label={t('在注册表编辑器中打开')} onClick={() => void run(api.openInRegedit(loc))} />
                )}
              </Code>
            ))}
          </motion.div>
        )}
      </AnimatePresence>

      {item.custom && (
        <motion.button
          layout="position"
          layoutDependency={tech}
          transition={{ layout: spring.height }}
          type="button"
          className="btn-ghost mt-3 flex h-8 w-full items-center justify-center gap-1.5 rounded-full"
          style={{ color: 'var(--danger-soft-text)', background: 'var(--danger-soft)' }}
          onClick={() =>
            setConfirm({
              title: t('删除「{name}」？', { name: item.name }),
              body: t('会从右键菜单里去掉这一项。删除会记成快照，之后可以在“快照”里撤销。'),
              confirmLabel: t('删除'),
              tone: 'danger',
              run: () => removeCustom(item),
            })
          }
        >
          <Icon name="delete" size={14} strokeWidth={2} />
          {t('删除这一项')}
        </motion.button>
      )}
    </>
  );
}

function Notice({ children }: { children: ReactNode }) {
  return (
    <div className="mb-1.5 rounded-lg px-2.5 py-1.5 text-[12px]" style={{ background: 'var(--warning-soft)', color: 'var(--warning-soft-text)' }}>
      {children}
    </div>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <dt style={{ color: 'var(--faint)' }}>{label}</dt>
      <dd className="m-0 min-w-0 break-words">{children}</dd>
    </>
  );
}

function Code({ label, value, children }: { label: string; value: string; children: ReactNode }) {
  return (
    <div className={label ? 'pt-2.5' : 'pt-1.5'}>
      {label && (
        <div className="pb-1 text-[12px]" style={{ color: 'var(--faint)' }}>
          {label}
        </div>
      )}
      <div className="flex items-start gap-1 rounded-lg py-1 pr-1 pl-2.5" style={{ background: 'var(--sel)' }}>
        <code className="mono min-w-0 flex-1 py-[3px] text-[11.5px] leading-[18px] break-all select-text" style={{ color: 'var(--text-2)' }}>
          {value}
        </code>
        <div className="flex flex-none items-center">{children}</div>
      </div>
    </div>
  );
}

function Action({ icon, label, onClick }: { icon: 'folder' | 'open' | 'copy' | 'check'; label: string; onClick: () => void }) {
  return (
    <Tooltip label={label} side="top">
      <button type="button" aria-label={label} onClick={onClick} className="icon-btn flex h-6 w-6 items-center justify-center rounded-md">
        <Icon name={icon} size={13} strokeWidth={2} />
      </button>
    </Tooltip>
  );
}

function CopyButton({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const timer = setTimeout(() => setDone(false), 1400);
    return () => clearTimeout(timer);
  }, [done]);
  return <Action icon={done ? 'check' : 'copy'} label={done ? t('已复制') : t('复制')} onClick={() => void copyText(text).then(() => setDone(true))} />;
}
