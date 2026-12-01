import { useEffect, useState } from 'react'
import { useData } from '../state'
import { Field, Modal, Thinking } from './ui'
import { Icon } from './Icon'
import { addDays, fmtShort, parseDate } from '../lib/dates'
import { useElapsed } from '../lib/hooks'
import { cx, plural } from '../lib/format'

const dow = (iso: string) => (parseDate(iso).getDay() + 6) % 7 // Mon=0

/** Choose a start date + number of days and ask Alfred to draft the schedule. */
export function PlanDialog({ open, onClose, initialStart, initialDays = 7 }: { open: boolean; onClose: () => void; initialStart?: string; initialDays?: number }) {
  const { today, plan, planJob } = useData()
  const [start, setStart] = useState(initialStart ?? today)
  const [days, setDays] = useState(initialDays)
  const [instructions, setInstructions] = useState('')
  const [keepEdited, setKeepEdited] = useState(true)
  useEffect(() => {
    if (open) { setStart(initialStart ?? today); setDays(initialDays); setInstructions('') }
  }, [open, initialStart, initialDays, today])

  const nextMon = addDays(today, 7 - dow(today))
  const presets: { label: string; start: string; days: number }[] = [
    { label: 'Today', start: today, days: 1 },
    { label: 'Tomorrow', start: addDays(today, 1), days: 1 },
    { label: 'Rest of this week', start: today, days: 7 - dow(today) },
    { label: 'Next week', start: nextMon, days: 7 },
  ]
  const end = addDays(start, days - 1)
  const tooEarly = start < today

  const go = () => {
    if (tooEarly) return
    onClose()
    void plan({ start_date: start, days, instructions: instructions.trim() || undefined, force: !keepEdited })
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Plan with Alfred"
      footer={
        <>
          <span className="text-[12.5px] text-muted">Takes about {plural(days, 'minute')}</span>
          <div className="flex-1" />
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn btn-violet" disabled={!!planJob || tooEarly} onClick={go}><Icon name="sparkle" size={17} />Draft schedule</button>
        </>
      }
    >
      <div className="space-y-4">
        <p className="text-[14px] text-muted">
          Alfred lays out your tasks, habits, focus time and breaks around your fixed commitments. You can drag things around afterwards.
        </p>
        <div className="flex flex-wrap gap-1.5">
          {presets.map((p) => (
            <button key={p.label} type="button" className="chip" aria-pressed={start === p.start && days === p.days} onClick={() => { setStart(p.start); setDays(p.days) }}>
              {p.label}
            </button>
          ))}
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Start">
            <input className="input" type="date" min={today} value={start} onChange={(e) => setStart(e.target.value)} />
          </Field>
          <Field label={`Days — ${days}`}>
            <input type="range" min={1} max={7} value={days} onChange={(e) => setDays(Number(e.target.value))} className="mt-3 w-full accent-[var(--violet)]" />
          </Field>
        </div>
        <p className="-mt-2 text-[13px] text-ink-2">
          {tooEarly ? <span className="text-bad">Pick today or later.</span> : days === 1 ? fmtShort(start) : `${fmtShort(start)} → ${fmtShort(end)}`}
        </p>
        <Field label="Anything to keep in mind? (optional)">
          <textarea className="input" rows={2} value={instructions} onChange={(e) => setInstructions(e.target.value)}
            placeholder="Keep it light — I’m tired. Gym at 6pm Wednesday." />
        </Field>
        {days > 1 && (
          <label className="flex items-start gap-2 text-[14px] text-ink-2">
            <input type="checkbox" className="mt-1 accent-[var(--accent)]" checked={keepEdited} onChange={(e) => setKeepEdited(e.target.checked)} />
            <span>Leave days I’ve edited or approved alone</span>
          </label>
        )}
        <p className="text-[12.5px] text-muted">Re-planning replaces planned blocks; anything marked done or skipped is kept.</p>
      </div>
    </Modal>
  )
}

/** Progress banner while the local model drafts schedules. */
export function PlanProgress({ className = '' }: { className?: string }) {
  const { planJob } = useData()
  const elapsed = useElapsed(!!planJob)
  if (!planJob) return null
  const expected = planJob.days * 65
  const pct = Math.min(95, Math.round((elapsed / expected) * 100))
  const mm = Math.floor(elapsed / 60), ss = String(elapsed % 60).padStart(2, '0')
  const label = planJob.days === 1 ? fmtShort(planJob.start_date) : `${fmtShort(planJob.start_date)} → ${fmtShort(addDays(planJob.start_date, planJob.days - 1))}`
  return (
    <div className={cx('animate-fade-up rounded-2xl border border-violet/25 bg-violet-soft px-4 py-3', className)} role="status">
      <div className="flex flex-wrap items-center justify-between gap-2 text-[14px]">
        <Thinking label={`Alfred is planning ${label}…`} />
        <span className="tabular-nums text-[12.5px] text-muted">{mm}:{ss} · about {plural(planJob.days, 'minute')} total</span>
      </div>
      <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-card">
        <div className="h-full rounded-full bg-violet transition-[width] duration-1000 ease-linear" style={{ width: `${pct}%` }} />
      </div>
      <p className="mt-1.5 text-[12px] text-muted">Feel free to keep using the app — you’ll get a note when it’s done.</p>
    </div>
  )
}
