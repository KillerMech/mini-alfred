import type { Household, ShareInput, Suggestion } from '../types'
import { daysBetween, fmtShort, fmtTime, relDay } from './dates'

/** Apply a share toggle to a household locally (optimistic update). */
export function applyShare(h: Household, s: ShareInput): Household {
  const flip = (ids: number[]) => (s.on ? [...new Set([...ids, s.grantee])] : ids.filter((x) => x !== s.grantee))
  return s.kind === 'calendar'
    ? { ...h, calendar_shared_with: flip(h.calendar_shared_with) }
    : { ...h, my_lists: h.my_lists.map((l) => (l.id === s.ref ? { ...l, shared_with: flip(l.shared_with) } : l)) }
}

/** "on Saturday at 9am", "by Dec 12", "" — when a suggestion would be seen to. */
export function suggestionWhen(item: Suggestion['item'], today: string): string {
  const day = (iso: string) => {
    const n = daysBetween(today, iso)
    if (n >= -1 && n <= 1) return relDay(iso, today).toLowerCase()
    if (n > 1 && n < 7) return `on ${longDay(iso)}`
    return `on ${fmtShort(iso)}`
  }
  const at = item.due_time ? ` at ${fmtTime(item.due_time)}` : ''
  if (item.do_date) return `${day(item.do_date)}${at}${item.due_date && item.due_date !== item.do_date ? `, due ${day(item.due_date).replace(/^on /, '')}` : ''}`
  if (item.due_date) return item.kind === 'todo' ? `by ${day(item.due_date).replace(/^on /, '')}` : `${day(item.due_date)}${at}`
  return at.trim()
}

const longDay = (iso: string) => {
  const [y, m, d] = iso.split('-').map(Number)
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { weekday: 'long' })
}
