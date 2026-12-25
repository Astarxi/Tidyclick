import fs from 'node:fs';
import path from 'node:path';
import { parseSync } from 'rolldown/utils';
import { afterAll, describe, expect, it } from 'vitest';
import { setLangForTest, t, tr } from './i18n';
import { EN } from './locales/en';

/** 源码里交给 t() 的全部原文 */
function sourceKeys() {
  const root = path.resolve(__dirname, '..');
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (/\.tsx?$/.test(e.name) && !/\.test\.|mock|locales/.test(e.name)) files.push(p);
    }
  };
  walk(root);
  const keys = new Set<string>();
  for (const f of files) {
    const text = fs.readFileSync(f, 'utf8');
    const { program } = parseSync(f, text, { lang: f.endsWith('x') ? 'tsx' : 'ts' });
    const visit = (n: unknown): void => {
      if (!n || typeof n !== 'object') return;
      if (Array.isArray(n)) return n.forEach(visit);
      const node = n as Record<string, any>;
      if (node.type === 'CallExpression' && node.callee?.type === 'Identifier' && node.callee.name === 't') {
        const a = node.arguments[0];
        const lits = a?.type === 'ConditionalExpression' ? [a.consequent, a.alternate] : [a];
        for (const l of lits) if (l?.type === 'Literal' && typeof l.value === 'string') keys.add(l.value);
      }
      for (const k of Object.keys(node)) visit(node[k]);
    };
    visit(program);
  }
  return keys;
}

describe('English translation', () => {
  afterAll(() => setLangForTest('zh'));
  const keys = sourceKeys();

  it('covers every string in the interface', () => {
    const missing = [...keys].filter((k) => EN[k] === undefined && EN[k.split('#')[0]] === undefined);
    expect(missing).toEqual([]);
  });

  it('keeps the placeholders of each string', () => {
    const names = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).filter((n) => n !== 's').sort();
    const wrong = Object.entries(EN).filter(([zh, en]) => names(zh).join() !== names(en).join());
    expect(wrong).toEqual([]);
  });

  it('shows Chinese by default and English when chosen, with plurals', () => {
    setLangForTest('zh');
    expect(t('关闭#window')).toBe('关闭');
    expect(t('{n} 项', { n: 3 })).toBe('3 项');
    setLangForTest('en');
    expect(t('关闭#window')).toBe('Close');
    expect(t('关闭#tag')).toBe('Off');
    expect(t('{n} 项', { n: 1 })).toBe('1 item');
    expect(t('{n} 项', { n: 3 })).toBe('3 items');
    expect(t('没有译文的句子')).toBe('没有译文的句子');
  });

  it('translates text from the core', () => {
    setLangForTest('en');
    expect(tr('关闭 3 个菜单项')).toBe('Turn off 3 menu items');
    expect(tr('撤销「关闭「Git Bash」」')).toBe('Undo “Turn off “Git Bash””');
    expect(tr('Git for Windows · 文件夹、空白处 · 经典菜单')).toBe('Git for Windows · Folders, Background · Classic menu');
    expect(tr('7-Zip 添加 · 文件 · Win11 一级菜单')).toBe('Added by 7-Zip · Files · Win11 top menu');
    expect(tr('「A」「B」「C」等 5 项在 Tidyclick 之外又被改过，可能是别的软件或手动改的。继续撤销会覆盖那次修改。')).toBe(
      '“A” “B” “C” and others (5 in all) changed outside Tidyclick, by another app or by hand. Undoing anyway overwrites that change.',
    );
    expect(tr('C:\\Program Files\\Git\\git-bash.exe')).toBe('C:\\Program Files\\Git\\git-bash.exe');
    setLangForTest('zh');
    expect(tr('关闭 3 个菜单项')).toBe('关闭 3 个菜单项');
  });
});
