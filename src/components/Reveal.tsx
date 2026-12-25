import { AnimatePresence, motion } from 'motion/react';
import { useRef, type ReactNode } from 'react';
import { useHeight } from '../lib/hooks';
import { fade, spring } from '../lib/motion';

/** 多出来、收回去的一段内容：高度用弹簧撑开、收起，下面的东西跟着滑，外面的卡片也跟着变高变矮 */
export function Reveal({ show, children }: { show: boolean; children: ReactNode }) {
  return (
    <AnimatePresence initial={false}>
      {show && (
        <motion.div
          className="overflow-hidden"
          initial={{ height: 0, opacity: 0 }}
          animate={{ height: 'auto', opacity: 1, transition: { height: spring.height, opacity: fade(0.28, 0.06) } }}
          exit={{ height: 0, opacity: 0, transition: { height: spring.height, opacity: fade(0.16) } }}
        >
          {children}
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** 原地换掉的一段字：旧的淡出、新的淡入；行数不一样时，高度滑过去 */
export function SwapText({ text }: { text: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const h = useHeight(box, [text]);
  return (
    <motion.span className="block overflow-hidden" initial={false} animate={{ height: h || 'auto' }} transition={spring.height}>
      <span ref={box} className="relative block">
        <AnimatePresence initial={false} mode="popLayout">
          <motion.span key={text} className="block" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: fade(0.24, 0.06) }} exit={{ opacity: 0, transition: fade(0.12) }}>
            {text}
          </motion.span>
        </AnimatePresence>
      </span>
    </motion.span>
  );
}
