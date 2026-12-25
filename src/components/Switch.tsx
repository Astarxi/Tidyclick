import { useRef, useState } from 'react';

interface Props {
  /** mixed：一组里有开有关 */
  checked: boolean | 'mixed';
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  size?: 'md' | 'sm';
}

/**
 * 自绘开关。圆钮用弹簧（阻尼 0.55 / 600ms，回弹约 13%）；
 * 按住时圆钮向行进方向拉宽 4px，松开回弹；滑过去的路上拉长、压扁一点，到位再变回圆。
 */
export function Switch({ checked, onChange, label, disabled, size = 'md' }: Props) {
  const [pressed, setPressed] = useState(false);
  const on = checked === true;
  const mixed = checked === 'mixed';
  const w = size === 'md' ? 36 : 30;
  const h = size === 'md' ? 20 : 17;
  const knob = h - 4;
  const travel = w - knob - 4;
  const stretch = pressed && !disabled ? 4 : 0;
  // 刚出现时不动，状态真的变过才有“拉长”的动画
  const last = useRef(checked);
  const moved = useRef(false);
  if (last.current !== checked) {
    last.current = checked;
    moved.current = true;
  }

  return (
    <button
      type="button"
      role={mixed ? 'checkbox' : 'switch'}
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onChange(checked === false);
      }}
      onPointerDown={() => setPressed(true)}
      onPointerUp={() => setPressed(false)}
      onPointerLeave={() => setPressed(false)}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft' && checked !== false) onChange(false);
        if (e.key === 'ArrowRight' && !on) onChange(true);
      }}
      className="relative flex-none rounded-full outline-offset-2"
      style={{
        width: w,
        height: h,
        background: on ? 'var(--on)' : mixed ? 'color-mix(in srgb, var(--on) 42%, var(--track))' : 'var(--track)',
        opacity: disabled ? 0.45 : 1,
        transition: 'background-color .26s var(--ease-out), opacity .2s var(--ease-out)',
      }}
    >
      <span
        className="absolute top-[2px] left-[2px] block"
        // 用 CSS 的弹簧曲线：由浏览器在主线程以外播放，拨开关引起的重算不会让圆钮卡住
        style={{ transform: `translateX(${on ? travel - stretch : mixed ? (travel - stretch) / 2 : 0}px)`, transition: 'transform .6s var(--spring-knob)' }}
      >
        <span
          key={String(checked)}
          className={`block rounded-full bg-white ${moved.current ? 'knob-slide' : ''}`}
          style={{
            width: knob + stretch,
            height: knob,
            boxShadow: '0 1px 3px rgba(0,0,0,.28)',
            transition: 'width .22s var(--ease-out)',
          }}
        />
      </span>
    </button>
  );
}
