export function fmtNum(v: number | null | undefined, digits = 1): string {
  if (v === null || v === undefined || Number.isNaN(v)) return '—'
  const r = Math.round(v * 10 ** digits) / 10 ** digits
  return r.toLocaleString(undefined, { maximumFractionDigits: digits })
}

export function fmtDelta(v: number | null | undefined, unit = ''): string {
  if (v === null || v === undefined) return '—'
  const s = v > 0 ? '+' : v < 0 ? '−' : '±'
  return `${s}${fmtNum(Math.abs(v))}${unit ? ' ' + unit : ''}`
}

/** 'good' | 'bad' | 'flat' for a change given a metric direction. */
export function trendTone(change: number | null | undefined, direction: string): 'good' | 'bad' | 'flat' {
  if (!change || direction === 'none') return 'flat'
  const better = direction === 'down' ? change < 0 : change > 0
  return better ? 'good' : 'bad'
}

export function plural(n: number, word: string, pluralWord = word + 's') {
  return `${n} ${n === 1 ? word : pluralWord}`
}

export function cx(...c: (string | false | null | undefined)[]): string {
  return c.filter(Boolean).join(' ')
}
