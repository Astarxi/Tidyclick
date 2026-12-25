import { describe, expect, it } from 'vitest';
import { twinHints, typesFirst, whereText, wordsOf } from './format';
import type { MenuItem } from './types';

const item = (id: string, name: string, more: Partial<MenuItem> = {}) =>
  ({ id, name, kind: 'shellEx', extended: false, fileTypes: [], file: null, detail: '', ...more }) as MenuItem;

describe('twinHints', () => {
  it('leaves names that appear once alone', () => {
    expect(twinHints([item('a', 'Open'), item('b', 'Copy as path')]).size).toBe(0);
  });

  it('tells twins apart by the files they show up for first', () => {
    const h = twinHints([
      item('zip', 'Extract All', { fileTypes: ['.zip'] }),
      item('more', 'extract all', { fileTypes: ['.7z', '.gz', '.rar', '.tar'] }),
    ]);
    expect(h.get('zip')).toBe('.zip');
    expect(h.get('more')).toBe('.7z 等 4 种');
  });

  it('falls back to the kind, then Shift, then the file behind it', () => {
    expect(twinHints([item('a', 'Edit', { kind: 'staticVerb' }), item('b', 'Edit')]).get('a')).toBe('静态命令');
    expect(twinHints([item('a', 'Edit', { extended: true }), item('b', 'Edit')]).get('a')).toBe('按住 Shift');
    const h = twinHints([item('a', 'Edit', { file: 'C:\\Tools\\one.dll' }), item('b', 'Edit', { file: 'D:\\two.dll' })]);
    expect([h.get('a'), h.get('b')]).toEqual(['one.dll', 'two.dll']);
  });

  it('says nothing when the twins cannot be told apart', () => {
    expect(twinHints([item('a', 'Edit'), item('b', 'Edit')]).size).toBe(0);
  });
});

describe('whereText', () => {
  it('names the places, and the file types when there are only some', () => {
    expect(whereText(['file', 'folder'], [])).toBe('文件、文件夹');
    expect(whereText(['file'], ['.iso', '.img'])).toBe('仅 .iso、.img 文件');
    expect(whereText(['file', 'folder'], ['.zip', '.7z', '.rar', '.gz'])).toBe('文件夹 · 仅 .zip、.7z 等 4 种文件');
    expect(whereText(['image'], ['.png'])).toBe('图片 · 仅 .png 文件');
    expect(whereText(['file', 'image'], ['.png', '.txt'])).toBe('仅 .png、.txt 文件');
  });
});

describe('searching', () => {
  it('finds an entry by its file types', () => {
    const item = { name: '压缩', source: { id: 'x', name: 'X', publisher: 'Y' }, detail: '', fileTypes: ['.tar', '.gz', '.zip'] } as unknown as Parameters<typeof wordsOf>[0];
    expect(wordsOf(item)).toContain('.zip');
  });
  it('writes the type that was searched for first', () => {
    expect(typesFirst(['.tar', '.gz', '.zip'], '.ZI')).toEqual(['.zip', '.tar', '.gz']);
    expect(typesFirst(['.tar', '.gz'], 'tar')).toEqual(['.tar', '.gz']);
  });
});
