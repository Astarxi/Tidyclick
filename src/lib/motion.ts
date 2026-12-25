import type { Transition } from 'motion/react';

// 动效规范 v0.2。Motion 的 bounce = 1 - 阻尼比。
export const spring = {
  /** 位移类（滑块、选中背景、分段切换）：阻尼 0.72，560ms */
  move: { type: 'spring', duration: 0.56, bounce: 0.28 },
  /** 开关圆钮：阻尼 0.55，600ms */
  knob: { type: 'spring', duration: 0.6, bounce: 0.45 },
  /** 高度变化：阻尼 0.9，480ms，几乎无回弹 */
  height: { type: 'spring', duration: 0.48, bounce: 0.1 },
  /** 弹出层：位移弹簧，稍快一点 */
  pop: { type: 'spring', duration: 0.52, bounce: 0.28 },
  /** 页面切换（主界面 ↔ 快照）：阻尼 0.88，几乎不回弹，两页交叉过渡 */
  page: { type: 'spring', duration: 0.5, bounce: 0.12 },
} satisfies Record<string, Transition>;

export const easeOut = [0.22, 1, 0.36, 1] as const;

/** 淡入淡出与颜色：ease-out 160–260ms */
export const fade = (duration = 0.22, delay = 0): Transition => ({ duration, delay, ease: easeOut });

/** 用户在系统里关了动画。只问一次，改了再更新：每问一次浏览器都要重新算一遍样式，一页几百行时会卡一下 */
const quiet = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
let still = quiet?.matches ?? false;
quiet?.addEventListener('change', (e) => (still = e.matches));
const calm = () => still;

/**
 * 位置和缩放写成一整条 transform。Motion 会把它交给浏览器在主线程以外播放：
 * 拨开关、换页的同时列表和预览也在重算，写成 y、scale 的动画要等它们算完，就会掉帧。
 */
export const pose = (y: number, scale = 1, x = 0) => `translate(${x}px, ${y}px) scale(${scale})`;

/** 出现、消失时从哪里来、到哪里去；关了动画就留在原地，只淡入淡出 */
export const away = (y: number, scale = 1, x = 0) => (calm() ? pose(0) : pose(y, scale, x));

/** 位移用的过渡；关了动画就直接到位 */
export const glide = (t: Transition): Transition => (calm() ? { duration: 0 } : t);
