import { motion } from 'motion/react';
import { Icon } from '../../components/Icon';
import { useCompact } from '../../lib/hooks';
import { t } from '../../lib/i18n';
import type { IconName } from '../../lib/icons';
import { fade, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';

/** 第一次打开时的说明：改动怎么看、会不会弄坏、怎么反悔。点“知道了”，或者应用过一次改动后就不再出现 */
export function Welcome() {
  const close = useStore((s) => s.closeWelcome);
  const compact = useCompact();
  const points: { icon: IconName; title: string; text: string }[] = [
    // 窗口窄时没有预览，不提右边
    ...(compact ? [] : [{ icon: 'eye' as const, title: t('边改边看'), text: t('右边就是这台电脑的右键菜单，拨一下开关马上看到变化。') }]),
    { icon: 'power', title: t('只隐藏，不删除'), text: t('关掉的随时能再打开，软件本身不受影响。') },
    { icon: 'undo', title: t('点“应用”才生效'), text: t('每次应用都留一张快照，一项或全部都能撤销。') },
  ];
  return (
    <motion.section className="overflow-hidden" aria-label={t('第一次使用')} exit={{ height: 0, opacity: 0, transition: { height: spring.height, opacity: fade(0.18) } }}>
      <div className="mx-5 mt-1 mb-2 flex flex-col gap-3 rounded-[14px] p-4" style={{ background: 'var(--hover)' }}>
        <div className="grid gap-4" style={{ gridTemplateColumns: `repeat(${points.length}, minmax(0, 1fr))` }}>
          {points.map((p) => (
            <div key={p.icon} className="min-w-0">
              <Icon name={p.icon} size={16} strokeWidth={2} />
              <div className="mt-1.5 font-semibold">{p.title}</div>
              <div className="mt-0.5 text-[12px] text-pretty" style={{ color: 'var(--sub)' }}>
                {p.text}
              </div>
            </div>
          ))}
        </div>
        <button type="button" onClick={close} className="btn-ghost h-[30px] self-start rounded-full px-3" style={{ boxShadow: 'inset 0 0 0 1px var(--border-strong)' }}>
          {t('知道了')}
        </button>
      </div>
    </motion.section>
  );
}
