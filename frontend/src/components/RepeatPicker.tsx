import { DAYS, DAY_LABEL, DAY_NAME, buildRule, describeRule, parseRule, type RecurKind } from '../lib/recur'
import { cx } from '../lib/format'

const KINDS: { value: RecurKind; label: string }[] = [
  { value: 'none', label: 'Never' },
  { value: 'daily', label: 'Daily' },
  { value: 'weekdays', label: 'Weekdays' },
  { value: 'weekly', label: 'Weekly' },
  { value: 'monthly', label: 'Monthly' },
  { value: 'every', label: 'Every N days' },
  { value: 'yearly', label: 'Yearly' },
]

/** Friendly editor producing a backend recurrence rule ('' = does not repeat). */
export function RepeatPicker({ value, onChange }: { value: string; onChange: (rule: string) => void }) {
  const s = parseRule(value)
  const set = (patch: Partial<typeof s>) => onChange(buildRule({ ...s, ...patch }))
  return (
    <fieldset>
      <legend className="field-label">Repeat</legend>
      <div className="flex flex-wrap gap-1.5">
        {KINDS.map((k) => (
          <button key={k.value} type="button" className="chip" aria-pressed={s.kind === k.value} onClick={() => set({ kind: k.value })}>
            {k.label}
          </button>
        ))}
      </div>
      {s.kind === 'weekly' && (
        <div className="mt-3 flex gap-1.5" role="group" aria-label="Days of the week">
          {DAYS.map((d) => {
            const on = s.days.includes(d)
            return (
              <button
                key={d}
                type="button"
                aria-pressed={on}
                aria-label={DAY_NAME[d]}
                onClick={() => set({ days: on ? s.days.filter((x) => x !== d) : [...s.days, d] })}
                className={cx(
                  'h-10 w-10 rounded-full text-[13px] font-semibold transition-colors',
                  on ? 'bg-accent text-accent-ink' : 'bg-sunk text-muted hover:text-ink',
                )}
              >
                {DAY_LABEL[d]}
              </button>
            )
          })}
        </div>
      )}
      {s.kind === 'monthly' && (
        <label className="mt-3 flex items-center gap-2 text-[14px] text-ink-2">
          On day
          <input className="input !w-20" type="number" inputMode="numeric" min={1} max={31} placeholder="—" value={s.monthDay}
            onChange={(e) => set({ monthDay: e.target.value })} />
          of the month
        </label>
      )}
      {s.kind === 'every' && (
        <label className="mt-3 flex items-center gap-2 text-[14px] text-ink-2">
          Every
          <input className="input !w-20" type="number" inputMode="numeric" min={1} value={s.every}
            onChange={(e) => set({ every: e.target.value })} />
          days
        </label>
      )}
      {s.kind !== 'none' && <p className="mt-2 text-[12px] text-muted">{describeRule(buildRule(s))}</p>}
    </fieldset>
  )
}
