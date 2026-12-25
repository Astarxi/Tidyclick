import type { Snapshot } from './types';

const cache = new WeakMap<Snapshot[], Map<string, number>>();

/**
 * 最后一次是在这里关掉的项：菜单项 id → 关掉的时间。
 * 现在还开着，就是后来又被别的东西打开了（软件更新、别的工具、Windows 升级都可能）。每次历史变了才重新算
 */
export function closedItems(history: Snapshot[]): Map<string, number> {
  let m = cache.get(history);
  if (!m) cache.set(history, (m = find(history)));
  return m;
}

function find(history: Snapshot[]): Map<string, number> {
  const out = new Map<string, number>();
  const seen = new Set<string>();
  // 快照从新到旧排，每一项只看最近的那次改动；撤销过的不算数，再往前看。
  // 一张快照里是按先后写的，还原时同一项可能连改几次，最后一次才算数，所以倒着看
  for (const s of history)
    for (const c of [...s.changes].reverse()) {
      if (!c.itemId || seen.has(c.itemId)) continue;
      // “检测到新菜单项”里点过“关闭它”的，记成那条的 undone
      const off = c.action === 'added' ? c.undone : c.action === 'disable' && !c.undone;
      if (c.undone && !off) continue;
      seen.add(c.itemId);
      if (off) out.set(c.itemId, s.time);
    }
  return out;
}
