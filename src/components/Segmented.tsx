import { AnimatePresence, motion } from 'motion/react';
import { useRef } from 'react';
import { away, pose, spring } from '../lib/motion';
import { t } from '../lib/i18n';
import type { IconName } from '../lib/icons';
import { Icon } from './Icon';
import { Thumb, useSlide } from './Thumb';

interface Option<T extends string> {
  value: T;
  label: string;
  /** 文字前的小图标，帮助一眼认出是哪一组选项（比如外观：显示器、月亮、太阳） */
  icon?: IconName;
  /** 文字后面的数量 */
  count?: number;
  /** 右上角的小圆点：这一边也有没应用的改动 */
  dot?: boolean;
}

interface Props<T extends string> {
  value: T;
  options: Option<T>[];
  onChange: (v: T) => void;
  label: string;
  size?: 'sm' | 'md';
  stretch?: boolean;
}

/** 自绘分段控件：选中底块用位移弹簧滑动（阻尼 0.72 / 560ms） */
export function Segmented<T extends string>({ value, options, onChange, label, size = 'sm', stretch }: Props<T>) {
  const box = useRef<HTMLDivElement>(null);
  const slide = useSlide(box, '[role=radio]', value);
  const h = size === 'sm' ? 26 : 30;
  return (
    <div
      ref={box}
      role="radiogroup"
      aria-label={label}
      className={`relative isolate flex rounded-full p-[2px] ${stretch ? 'w-full' : ''}`}
      style={{ background: 'var(--seg-bg)' }}
      onKeyDown={(e) => {
        const i = options.findIndex((o) => o.value === value);
        if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
          e.preventDefault();
          const n = (i + (e.key === 'ArrowRight' ? 1 : -1) + options.length) % options.length;
          onChange(options[n].value);
          (e.currentTarget.children[n] as HTMLElement | undefined)?.focus();
        }
      }}
    >
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            tabIndex={on ? 0 : -1}
            onClick={() => onChange(o.value)}
            className={`focus-inset relative rounded-full px-3 text-center text-[12px] font-medium whitespace-nowrap ${stretch ? 'flex-1' : ''}`}
            style={{ height: h, color: on ? 'var(--text)' : 'var(--sub)', transition: 'color .22s var(--ease-out)' }}
          >
            {on && <Thumb slide={slide} className="rounded-full" style={{ background: 'var(--seg-thumb)', boxShadow: 'var(--seg-shadow)' }} />}
            <span className="relative flex items-center justify-center gap-1.5">
              {o.icon && <Icon name={o.icon} size={14} strokeWidth={1.9} />}
              {o.label}
              {o.count !== undefined && (
                <span className="tabular font-normal" style={{ color: 'var(--faint)' }}>
                  {o.count}
                </span>
              )}
              <AnimatePresence>
                {o.dot && (
                  <motion.span
                    role="img"
                    aria-label={t('有没应用的改动')}
                    className="absolute top-[5px] -right-[8px] h-1.5 w-1.5 rounded-full"
                    style={{ background: 'var(--warning)' }}
                    initial={{ transform: away(0, 0) }}
                    animate={{ transform: pose(0) }}
                    exit={{ transform: away(0, 0) }}
                    transition={spring.move}
                  />
                )}
              </AnimatePresence>
            </span>
          </button>
        );
      })}
    </div>
  );
}
