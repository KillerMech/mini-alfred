// Recurrence rules accepted by the backend:
// daily | weekdays | weekly | weekly:mon,thu | monthly | monthly:15 | every:N | yearly

export const DAYS = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'] as const
export const DAY_LABEL: Record<string, string> = { mon: 'M', tue: 'T', wed: 'W', thu: 'T', fri: 'F', sat: 'S', sun: 'S' }
export const DAY_NAME: Record<string, string> = { mon: 'Mon', tue: 'Tue', wed: 'Wed', thu: 'Thu', fri: 'Fri', sat: 'Sat', sun: 'Sun' }

export type RecurKind = 'none' | 'daily' | 'weekdays' | 'weekly' | 'monthly' | 'every' | 'yearly'
export interface RecurState {
  kind: RecurKind
  days: string[]
  monthDay: string
  every: string
}

export function parseRule(rule: string | null | undefined): RecurState {
  const s: RecurState = { kind: 'none', days: [], monthDay: '', every: '3' }
  if (!rule) return s
  if (rule === 'daily' || rule === 'weekdays' || rule === 'yearly') return { ...s, kind: rule }
  if (rule.startsWith('weekly')) return { ...s, kind: 'weekly', days: rule.split(':')[1]?.split(',').filter(Boolean) ?? [] }
  if (rule.startsWith('monthly')) return { ...s, kind: 'monthly', monthDay: rule.split(':')[1] ?? '' }
  if (rule.startsWith('every:')) return { ...s, kind: 'every', every: rule.slice(6) }
  return s
}

export function buildRule(s: RecurState): string {
  switch (s.kind) {
    case 'none': return ''
    case 'daily': case 'weekdays': case 'yearly': return s.kind
    case 'weekly': {
      const d = DAYS.filter((x) => s.days.includes(x))
      return d.length ? `weekly:${d.join(',')}` : 'weekly'
    }
    case 'monthly': {
      const n = parseInt(s.monthDay, 10)
      return n >= 1 && n <= 31 ? `monthly:${n}` : 'monthly'
    }
    case 'every': {
      const n = parseInt(s.every, 10)
      return n >= 1 ? `every:${n}` : 'every:1'
    }
  }
}

export function describeRule(rule: string): string {
  const s = parseRule(rule)
  switch (s.kind) {
    case 'none': return 'Does not repeat'
    case 'daily': return 'Every day'
    case 'weekdays': return 'Every weekday'
    case 'yearly': return 'Every year'
    case 'weekly': return s.days.length ? `Weekly on ${s.days.map((d) => DAY_NAME[d]).join(', ')}` : 'Every week'
    case 'monthly': return s.monthDay ? `Monthly on the ${ordinal(Number(s.monthDay))}` : 'Every month'
    case 'every': return Number(s.every) === 1 ? 'Every day' : `Every ${s.every} days`
  }
}

export function ordinal(n: number): string {
  const s = ['th', 'st', 'nd', 'rd']
  const v = n % 100
  return n + (s[(v - 20) % 10] || s[v] || s[0])
}
