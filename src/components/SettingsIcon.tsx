import { motion, useReducedMotion } from 'motion/react';
import { spring } from '../lib/motion';

const KNOB = 2.5;
const LEFT = 2.25;
const RIGHT = 15.75;

/** 一条滑轨：圆钮是空心的，所以线在圆钮两边断开，跟着圆钮一起伸缩 */
function Track({ y, x }: { y: number; x: number }) {
  // MotionConfig 只管 transform，这里动的是 SVG 属性，“减少动画”要自己处理
  const transition = useReducedMotion() ? { duration: 0 } : spring.move;
  return (
    <>
      <motion.line x1={LEFT} y1={y} y2={y} initial={false} animate={{ x2: x - KNOB }} transition={transition} />
      <motion.line x2={RIGHT} y1={y} y2={y} initial={false} animate={{ x1: x + KNOB }} transition={transition} />
      <motion.circle cy={y} r={KNOB} initial={false} animate={{ cx: x }} transition={transition} />
    </>
  );
}

/**
 * 标题栏的设置图标：两条滑轨。按 18px 原尺寸画（不从 24 网格缩小），小尺寸下线条才够清楚。
 * 指上去两个圆钮先往外让一点，打开设置后滑到对面。
 */
export function SettingsIcon({ open, hover }: { open: boolean; hover: boolean }) {
  const shift = open ? 4 : hover ? -1.25 : 0;
  return (
    <svg width={18} height={18} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" aria-hidden="true" className="block flex-none">
      <Track y={4.75} x={11 - shift} />
      <Track y={13.25} x={7 + shift} />
    </svg>
  );
}
