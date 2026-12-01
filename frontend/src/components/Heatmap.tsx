import type { DayCount } from '../types'
import { fmtShort, parseDate } from '../lib/dates'
import { plural } from '../lib/format'

/** 28-day activity grid, columns = weekdays (Mon..Sun), aligned so the last cell is today. */
export function Heatmap({ days }: { days: DayCount[] }) {
  const max = Math.max(1, ...days.map((d) => d.n))
  const level = (n: number) => (n === 0 ? 0 : Math.min(4, Math.ceil((n / max) * 4)))
  const firstDow = days.length ? (parseDate(days[0].date).getDay() + 6) % 7 : 0
  const total = days.reduce((a, d) => a + d.n, 0)
  const active = days.filter((d) => d.n > 0).length
  return (
    <div>
      <div className="mb-3 flex items-baseline justify-between gap-2">
        <div className="font-serif text-[26px] leading-none text-ink">{total}</div>
        <div className="text-[12.5px] text-muted">done · active {plural(active, 'day')} of {days.length}</div>
      </div>
      <div className="mx-auto grid max-w-[300px] grid-cols-7 gap-1.5" role="list" aria-label="Completions per day, last 28 days">
        {['M', 'T', 'W', 'T', 'F', 'S', 'S'].map((d, i) => (
          <div key={i} className="text-center text-[10px] font-semibold text-muted" aria-hidden="true">{d}</div>
        ))}
        {Array.from({ length: firstDow }).map((_, i) => <div key={'p' + i} aria-hidden="true" />)}
        {days.map((d, i) => (
          <div
            key={d.date}
            role="listitem"
            title={`${fmtShort(d.date)} — ${plural(d.n, 'completion')}`}
            aria-label={`${fmtShort(d.date)}: ${plural(d.n, 'completion')}`}
            className="aspect-square rounded-[6px] transition-transform hover:scale-110"
            style={{
              background: `var(--heat-${level(d.n)})`,
              outline: i === days.length - 1 ? '2px solid var(--ink)' : undefined,
              outlineOffset: i === days.length - 1 ? '1px' : undefined,
            }}
          />
        ))}
      </div>
      <div className="mx-auto mt-2 flex max-w-[300px] items-center justify-end gap-1 text-[10.5px] text-muted" aria-hidden="true">
        Less {[0, 1, 2, 3, 4].map((l) => <span key={l} className="h-2.5 w-2.5 rounded-[3px]" style={{ background: `var(--heat-${l})` }} />)} More
      </div>
    </div>
  )
}
