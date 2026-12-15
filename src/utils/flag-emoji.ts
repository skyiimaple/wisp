import * as flagSvgs from 'country-flag-icons/string/3x2';

const FLAG_SVGS = flagSvgs as Record<string, string>;
const RI_A = 0x1f1e6;
const RI_Z = 0x1f1ff;
const FLAG_EMOJI_RE = /[\u{1F1E6}-\u{1F1FF}]{2}/gu;

const flagUrlCache = new Map<string, string | null>();

export type TextSegment =
  | { type: 'text'; value: string }
  | { type: 'flag'; value: string; code: string };

export function flagEmojiToCountryCode(flag: string): string | null {
  const chars = [...flag];
  if (chars.length !== 2) return null;
  const first = chars[0]?.codePointAt(0);
  const second = chars[1]?.codePointAt(0);
  if (
    first === undefined ||
    second === undefined ||
    first < RI_A ||
    first > RI_Z ||
    second < RI_A ||
    second > RI_Z
  ) {
    return null;
  }
  return String.fromCharCode(first - RI_A + 65, second - RI_A + 65);
}

export function getFlagDataUrl(code: string): string | null {
  const key = code.toUpperCase();
  if (flagUrlCache.has(key)) return flagUrlCache.get(key) ?? null;
  const svg = FLAG_SVGS[key];
  const url = svg ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}` : null;
  flagUrlCache.set(key, url);
  return url;
}

export function splitTextWithFlags(input: string): TextSegment[] {
  if (!input) return [];

  const segments: TextSegment[] = [];
  let lastIndex = 0;

  for (const match of input.matchAll(FLAG_EMOJI_RE)) {
    const value = match[0];
    const index = match.index ?? 0;
    if (index > lastIndex) {
      segments.push({ type: 'text', value: input.slice(lastIndex, index) });
    }

    const code = flagEmojiToCountryCode(value);
    if (code && FLAG_SVGS[code]) {
      segments.push({ type: 'flag', value, code });
    } else {
      segments.push({ type: 'text', value });
    }
    lastIndex = index + value.length;
  }

  if (lastIndex < input.length) {
    segments.push({ type: 'text', value: input.slice(lastIndex) });
  }

  return segments.length > 0 ? segments : [{ type: 'text', value: input }];
}
