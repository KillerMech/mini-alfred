// Dates come from the server as local-time strings: YYYY-MM-DD and YYYY-MM-DD HH:MM.

const pad = (n: number) => String(n).padStart(2, '0')

export function isoDate(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** Parse YYYY-MM-DD (optionally followed by time) as a local Date. */
export function parseDate(s: string): Date {
  const [y, m, d] = s.slice(0, 10).split('-').map(Number)
  const t = s.length > 10 ? s.slice(11, 16).split(':').map(Number) : [0, 0]
  return new Date(y, (m || 1) - 1, d || 1, t[0] || 0, t[1] || 0)
}

export function addDays(iso: string, n: number): string {
  const d = parseDate(iso)
  d.setDate(d.getDate() + n)
  return isoDate(d)
}

export function daysBetween(a: string, b: string): number {
  return Math.round((parseDate(b).getTime() - parseDate(a).getTime()) / 86400000)
}

const WD = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const MO = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

export function fmtShort(iso: string): string {
  const d = parseDate(iso)
  return `${WD[d.getDay()]}, ${MO[d.getMonth()]} ${d.getDate()}`
}

export function fmtLong(iso: string): string {
  return parseDate(iso).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })
}

export function fmtMonthDay(iso: string): string {
  const d = parseDate(iso)
  return `${MO[d.getMonth()]} ${d.getDate()}`
}

/** 12h time from HH:MM. */
export function fmtTime(hhmm: string): string {
  const [h, m] = hhmm.split(':').map(Number)
  const ap = h >= 12 ? 'pm' : 'am'
  const h12 = h % 12 || 12
  return m ? `${h12}:${pad(m)}${ap}` : `${h12}${ap}`
}

/** Friendly relative label for a date vs today. */
export function relDay(iso: string, today: string): string {
  const n = daysBetween(today, iso)
  if (n === 0) return 'Today'
  if (n === 1) return 'Tomorrow'
  if (n === -1) return 'Yesterday'
  if (n > 1 && n < 7) return WD[parseDate(iso).getDay()]
  if (n < 0 && n > -7) return `${-n} days ago`
  return fmtMonthDay(iso)
}

/** "YYYY-MM-DD HH:MM" → friendly stamp. */
export function fmtStamp(stamp: string, today: string): string {
  const day = stamp.slice(0, 10)
  const t = stamp.slice(11, 16)
  return t ? `${relDay(day, today)} · ${fmtTime(t)}` : relDay(day, today)
}

export function greeting(now: string): string {
  const h = Number(now.slice(11, 13))
  if (h < 5) return 'Good evening'
  if (h < 12) return 'Good morning'
  if (h < 17) return 'Good afternoon'
  return 'Good evening'
}

/** datetime-local value ("YYYY-MM-DDTHH:MM") ↔ server ("YYYY-MM-DD HH:MM"). */
export const toLocalInput = (s: string | null | undefined) => (s ? s.replace(' ', 'T').slice(0, 16) : '')
export const fromLocalInput = (s: string) => s.replace('T', ' ')
