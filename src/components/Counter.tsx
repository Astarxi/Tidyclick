/** 一位一位滚动的数字：数变了，只有变的那几位转过去 */
export function Counter({ value, className }: { value: number; className?: string }) {
  const digits = String(Math.max(0, Math.round(value))).split('');
  return (
    <span className={`counter ${className ?? ''}`}>
      <span className="sr-only">{value}</span>
      {digits.map((d, i) => (
        // 从个位数起编号：9 → 10 时个位还是同一列，新加的是十位
        <span key={digits.length - i} aria-hidden="true" className="counter-digit" style={{ transform: `translateY(${-Number(d) * 1.4}em)` }}>
          {[0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => (
            <span key={n}>{n}</span>
          ))}
        </span>
      ))}
    </span>
  );
}
