interface Props<T extends string> {
  value: T;
  options: { value: T; label: string; count?: number }[];
  onChange: (v: T) => void;
  label: string;
}

/** 一排胶囊，选中的那颗变成黑底（深色下是白底）。用来筛选内容；切换视图用 Segmented */
export function Chips<T extends string>({ value, options, onChange, label }: Props<T>) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="flex gap-1.5"
      onKeyDown={(e) => {
        if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
        e.preventDefault();
        const i = options.findIndex((o) => o.value === value);
        const n = (i + (e.key === 'ArrowRight' ? 1 : -1) + options.length) % options.length;
        onChange(options[n].value);
        (e.currentTarget.children[n] as HTMLElement | undefined)?.focus();
      }}
    >
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button key={o.value} type="button" role="radio" aria-checked={on} tabIndex={on ? 0 : -1} onClick={() => onChange(o.value)} className="chip-btn h-[30px] rounded-full px-3 text-[12.5px] font-medium whitespace-nowrap">
            <span className="flex items-center gap-1.5">
              {o.label}
              {o.count !== undefined && <span className="tabular font-normal opacity-60">{o.count}</span>}
            </span>
          </button>
        );
      })}
    </div>
  );
}
