import { describe, expect, it } from 'vitest';
import {
  flagEmojiToCountryCode,
  getFlagDataUrl,
  splitTextWithFlags,
} from '@/utils/flag-emoji';

describe('flagEmojiToCountryCode', () => {
  it('maps regional indicator pairs to ISO codes', () => {
    expect(flagEmojiToCountryCode('🇺🇸')).toBe('US');
    expect(flagEmojiToCountryCode('🇭🇰')).toBe('HK');
    expect(flagEmojiToCountryCode('🇯🇵')).toBe('JP');
    expect(flagEmojiToCountryCode('🇹🇼')).toBe('TW');
  });

  it('rejects non-flag text', () => {
    expect(flagEmojiToCountryCode('US')).toBeNull();
    expect(flagEmojiToCountryCode('😀')).toBeNull();
  });
});

describe('getFlagDataUrl', () => {
  it('returns a data URL for known countries', () => {
    const url = getFlagDataUrl('HK');
    expect(url).toMatch(/^data:image\/svg\+xml/);
    expect(url).toContain('svg');
  });

  it('returns null for unknown codes', () => {
    expect(getFlagDataUrl('ZZ')).toBeNull();
  });
});

describe('splitTextWithFlags', () => {
  it('keeps plain text unchanged', () => {
    expect(splitTextWithFlags('直连')).toEqual([{ type: 'text', value: '直连' }]);
  });

  it('splits trailing and leading flag emoji', () => {
    expect(splitTextWithFlags('美国-anyt🇺🇸')).toEqual([
      { type: 'text', value: '美国-anyt' },
      { type: 'flag', value: '🇺🇸', code: 'US' },
    ]);
    expect(splitTextWithFlags('🇭🇰香港01')).toEqual([
      { type: 'flag', value: '🇭🇰', code: 'HK' },
      { type: 'text', value: '香港01' },
    ]);
  });

  it('supports multiple flags in one label', () => {
    expect(splitTextWithFlags('中继🇯🇵→🇺🇸出口')).toEqual([
      { type: 'text', value: '中继' },
      { type: 'flag', value: '🇯🇵', code: 'JP' },
      { type: 'text', value: '→' },
      { type: 'flag', value: '🇺🇸', code: 'US' },
      { type: 'text', value: '出口' },
    ]);
  });
});
