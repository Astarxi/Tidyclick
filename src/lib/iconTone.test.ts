import { describe, expect, it } from 'vitest';
import { toneOf } from './iconTone';

const px = (...colors: number[][]) => colors.flat();

describe('toneOf', () => {
  it('finds icons that are all white or all black', () => {
    expect(toneOf(px([255, 255, 255, 255], [240, 240, 240, 255], [0, 0, 0, 0]))).toBe('light');
    expect(toneOf(px([0, 0, 0, 255], [93, 93, 93, 255], [255, 255, 255, 10]))).toBe('dark');
  });

  it('leaves coloured, mixed and empty icons alone', () => {
    expect(toneOf(px([250, 200, 40, 255], [250, 200, 40, 255]))).toBe('normal');
    expect(toneOf(px([255, 255, 255, 255], [0, 0, 0, 255]))).toBe('normal');
    expect(toneOf(px([0, 0, 0, 0]))).toBe('normal');
  });
});
