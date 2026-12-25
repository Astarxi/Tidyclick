import { AnimatePresence, motion } from 'motion/react';
import { useEffect, useRef } from 'react';
import { Icon } from '../../components/Icon';
import { away, easeOut, pose, spring } from '../../lib/motion';
import { useStore } from '../../lib/store';
import { t } from '../../lib/i18n';

/** 改动要写 HKLM 但当前没有管理员权限时出现 */
export function ElevationDialog() {
  const open = useStore((s) => s.needElevation);
  const relaunch = useStore((s) => s.relaunchElevated);
  const primary = useRef<HTMLButtonElement>(null);
  const close = () => useStore.setState({ needElevation: false });

  useEffect(() => {
    if (!open) return;
    primary.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && close();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div key="elev" className="fixed inset-0 z-[60] flex items-start justify-center pt-[160px]">
          <motion.div
            className="scrim absolute inset-0"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, transition: { duration: 0.3, ease: easeOut } }}
            exit={{ opacity: 0, transition: { duration: 0.18 } }}
            onClick={close}
          />
          <motion.div
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="elev-title"
            className="relative w-[440px] rounded-2xl p-5"
            style={{ background: 'var(--float)', border: '1px solid var(--float-border)', boxShadow: 'var(--float-shadow)' }}
            initial={{ opacity: 0, transform: away(-8, 0.97) }}
            animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: { duration: 0.2, ease: easeOut } } }}
            exit={{ opacity: 0, transform: away(0, 0.98), transition: { duration: 0.14 } }}
          >
            <div className="flex gap-3.5">
              <span className="flex h-9 w-9 flex-none items-center justify-center rounded-[10px]" style={{ background: 'var(--warning-soft)', color: 'var(--warning-soft-text)' }}>
                <Icon name="shield" size={18} strokeWidth={1.75} />
              </span>
              <div className="min-w-0 flex-1">
                <div id="elev-title" className="text-[15px] font-semibold">
                  {t('需要管理员权限')}
                </div>
                <p className="m-0 mt-1.5 leading-relaxed" style={{ color: 'var(--sub)' }}>
                  {t('这次改动里有系统级的菜单项，要写入 HKEY_LOCAL_MACHINE。以管理员身份重新打开 Tidyclick 后，没应用的改动会自动带过去。')}
                </p>
              </div>
            </div>
            <div className="mt-5 flex justify-end gap-2">
              <button type="button" onClick={close} className="btn-ghost h-8 rounded-full px-3.5">
                {t('取消')}
              </button>
              <button ref={primary} type="button" onClick={() => relaunch()} className="btn-primary h-8 rounded-full px-3.5">
                {t('以管理员身份重新打开')}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
