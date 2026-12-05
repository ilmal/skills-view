// Number, size and time formatting.

/** 1234567 → "1,234,567". */
export function n(v: number): string {
  return Math.round(v).toLocaleString('en-US');
}

/** Tokens: 950 → "950", 12_400 → "12.4k", 1_250_000 → "1.25M". */
export function tok(v: number): string {
  const a = Math.abs(v);
  if (a >= 1e6) return `${(v / 1e6).toFixed(2)}M`;
  if (a >= 1e4) return `${(v / 1e3).toFixed(1)}k`;
  if (a >= 1e3) return `${(v / 1e3).toFixed(2)}k`;
  return String(Math.round(v));
}

/** Signed tokens: "+12.4k" / "−3.1k". */
export function dtok(v: number): string {
  return v >= 0 ? `+${tok(v)}` : `−${tok(-v)}`;
}

/** Milliseconds → "850ms", "12.3s", "4m 05s", "2h 14m", "3d 4h". */
export function dur(ms: number): string {
  if (ms < 1000) return `${String(Math.round(ms))}ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${String(m)}m ${String(Math.round(s % 60)).padStart(2, '0')}s`;
  const h = Math.floor(m / 60);
  if (h < 48) return `${String(h)}h ${String(m % 60).padStart(2, '0')}m`;
  return `${String(Math.floor(h / 24))}d ${String(h % 24)}h`;
}

/** ISO timestamp → "2026-12-05 14:03". */
export function when(iso: string | null): string {
  return iso === null ? '—' : iso.slice(0, 16).replace('T', ' ');
}

/** Share as a percent string. */
export function pct(part: number, whole: number): string {
  return whole <= 0 ? '0%' : `${((100 * part) / whole).toFixed(part / whole < 0.1 ? 1 : 0)}%`;
}

/** Median of a list (0 when empty). */
export function median(xs: readonly number[]): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  const mid = Math.floor(s.length / 2);
  return s.length % 2 === 1 ? (s[mid] ?? 0) : ((s[mid - 1] ?? 0) + (s[mid] ?? 0)) / 2;
}
