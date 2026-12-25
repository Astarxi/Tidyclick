import { AnimatePresence, motion } from 'motion/react';
import { useEffect } from 'react';
import { away, easeOut, pose, spring } from '../lib/motion';
import { useStore } from '../lib/store';
import { Icon } from './Icon';
import { t } from '../lib/i18n';

export function ToastHost() {
  const toast = useStore((s) => s.toast);
  const hide = useStore((s) => s.hideToast);

  useEffect(() => {
    if (!toast || !toast.duration) return;
    const t = window.setTimeout(() => hide(toast.id), toast.duration);
    return () => window.clearTimeout(t);
  }, [toast, hide]);

  const tone = toast?.tone ?? 'success';
  const color = tone === 'danger' ? 'var(--danger-soft-text)' : tone === 'info' ? 'var(--info-soft-text)' : 'var(--on)';
  const icon = tone === 'danger' ? 'danger' : tone === 'info' ? 'info' : 'success';

  return (
    <div className="pointer-events-none fixed inset-x-0 top-[52px] z-[90] flex justify-center" role="status" aria-live="polite">
      <AnimatePresence mode="popLayout">
        {toast && (
          <motion.div
            key={toast.id}
            initial={{ opacity: 0, transform: away(-18, 0.96) }}
            animate={{ opacity: 1, transform: pose(0), transition: { ...spring.pop, opacity: { duration: 0.26, ease: easeOut } } }}
            exit={{ opacity: 0, transform: away(-12, 0.97), transition: { duration: 0.2, ease: easeOut } }}
            className="pointer-events-auto flex h-11 max-w-[560px] items-center gap-2.5 rounded-xl pr-1.5 pl-3.5"
            style={{
              background: 'var(--toast)',
              boxShadow: 'var(--lift-2)',
            }}
          >
            <span style={{ color }}>
              <Icon name={icon} size={16} strokeWidth={2} />
            </span>
            <span className="mr-1 flex-1 truncate">{toast.text}</span>
            {toast.action ? (
              <button
                type="button"
                className="btn-ghost h-8 rounded-full px-3 font-medium"
                style={{ color: 'var(--accent-soft-text)' }}
                onClick={() => {
                  toast.action!.run();
                  hide(toast.id);
                }}
              >
                {toast.action.label}
              </button>
            ) : (
              <button type="button" aria-label={t('关闭提示')} className="icon-btn flex h-8 w-8 items-center justify-center rounded-[7px]" onClick={() => hide(toast.id)}>
                <Icon name="close" size={14} strokeWidth={2} />
              </button>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
