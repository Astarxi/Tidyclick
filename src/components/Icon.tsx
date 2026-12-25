import type { CSSProperties } from 'react';
import { ICONS, type IconName } from '../lib/icons';

interface Props {
  name: IconName;
  size?: number;
  className?: string;
  style?: CSSProperties;
  /** 不传时按尺寸取规范线宽 */
  strokeWidth?: number;
}

/** 线宽规范：16px 用 2，20px 用 1.75，24px 及以上用 1.5 */
export const strokeFor = (size: number) => (size <= 16 ? 2 : size <= 20 ? 1.75 : 1.5);

export function Icon({ name, size = 16, className, style, strokeWidth }: Props) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth ?? strokeFor(size)}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={className}
      style={{ flex: 'none', display: 'block', ...style }}
    >
      <path d={ICONS[name]} />
    </svg>
  );
}
