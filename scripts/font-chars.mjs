// Lists the characters kept in the bundled Noto Sans SC subset (see .github/workflows/font.yml):
// the 3,755 most common hanzi (GB 2312 level 1), CJK and full-width punctuation, and every
// non-ASCII character used in the interface and the engine. Prints them as one UTF-8 line.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..');
const chars = new Set();

// GB 2312 level 1: rows 0xB0–0xD7, cells 0xA1–0xFE (row 0xD7 ends at 0xF9)
const gbk = new TextDecoder('gbk');
for (let row = 0xb0; row <= 0xd7; row++) {
  for (let cell = 0xa1; cell <= (row === 0xd7 ? 0xf9 : 0xfe); cell++) {
    chars.add(gbk.decode(new Uint8Array([row, cell])));
  }
}

const range = (from, to) => {
  for (let c = from; c <= to; c++) chars.add(String.fromCodePoint(c));
};
range(0x3000, 0x303f); // CJK symbols and punctuation
range(0xff01, 0xff5e); // full-width forms
range(0x2010, 0x2027); // dashes, quotes, ellipsis, middle dot

for (const dir of ['src', 'crates', 'src-tauri/src']) {
  for (const f of readdirSync(join(root, dir), { recursive: true })) {
    if (!/\.(ts|tsx|css|rs)$/.test(f)) continue;
    for (const ch of readFileSync(join(root, dir, f), 'utf8')) {
      if (ch.codePointAt(0) > 0x7f) chars.add(ch);
    }
  }
}

chars.delete('�');
process.stdout.write([...chars].sort().join('') + '\n');
