import { useEffect, useState } from 'react'
import { api } from '../api'
import type { Goal, Task, TaskInput, TaskKind } from '../types'
import { useAct, useData, useSir } from '../state'
import { ConfirmButton, Field, Modal, Segmented } from './ui'
import { RepeatPicker } from './RepeatPicker'
import { AreaSelect } from './AreaSelect'
import { Icon } from './Icon'
import { addDays, fmtShort, fromLocalInput, parseDate, toLocalInput } from '../lib/dates'
import { effectiveWeight, WEIGHT_STEPS, weightLabel } from '../lib/weight'
import { ImportanceBar } from './Importance'
import { cx } from '../lib/format'

export interface TaskForm {
  kind: TaskKind
  title: string
  notes: string
  area: string
  due_date: string // task: the date · habit: next occurrence · to-do: deadline
  due_time: string // task: the time · habit: preferred time
  do_date: string // to-do: planned day
  remind_at: string // datetime-local format
  priority: number
  recur: string
  goal_id: number
  estimate: string // minutes
  weight: number | null // null = let Alfred decide
}

const fromTask = (t: Task | null, defaults?: Partial<TaskForm>): TaskForm => ({
  kind: t?.kind ?? 'todo',
  title: t?.title ?? '',
  notes: t?.notes ?? '',
  area: t?.area ?? '',
  due_date: t?.due_date ?? '',
  due_time: t?.due_time ?? '',
  do_date: t?.do_date ?? '',
  remind_at: toLocalInput(t?.remind_at),
  priority: t?.priority ?? 2,
  recur: t?.recur ?? '',
  goal_id: t?.goal_id ?? 0,
  estimate: t?.estimate_min ? String(t.estimate_min) : '',
  weight: t?.weight ?? null,
  ...defaults,
})

export const KIND_INFO: Record<TaskKind, { label: string; icon: string; blurb: string; noun: string }> = {
  habit: { label: 'Habit', icon: '🔁', blurb: 'A routine — daily or every so often, any time that suits.', noun: 'habit' },
  task: { label: 'Task', icon: '🕰️', blurb: 'Happens at a set date and time. Pinned on your schedule.', noun: 'task' },
  todo: { label: 'To-do', icon: '📋', blurb: 'Get it done eventually. Alfred fits it into free time.', noun: 'to-do' },
}

/** Clear fields that don't apply to a kind, so a kind change also cleans up the record. */
function forKind(f: TaskForm, kind: TaskKind): TaskForm {
  if (kind === 'todo') return { ...f, kind, recur: '', due_time: '', remind_at: '' }
  if (kind === 'habit') return { ...f, kind, do_date: '', recur: f.recur || 'daily' }
  return { ...f, kind, do_date: '' }
}

function nextDow(today: string, dow: number) {
  const cur = (parseDate(today).getDay() + 6) % 7
  return addDays(today, ((dow - cur + 7) % 7) || 7)
}

/** Create or edit a habit / task / to-do. `task === null` with `open` creates a new one. */
export function TaskEditor({ open, task, onClose, defaults }: { open: boolean; task: Task | null; onClose: () => void; defaults?: Partial<TaskForm> }) {
  const sir = useSir()
  const { today } = useData()
  const act = useAct()
  const [f, setF] = useState<TaskForm>(() => fromTask(task, defaults))
  const [goals, setGoals] = useState<Goal[]>([])
  const [busy, setBusy] = useState(false)
  const [more, setMore] = useState(false)
  const set = <K extends keyof TaskForm>(k: K, v: TaskForm[K]) => setF((x) => ({ ...x, [k]: v }))

  useEffect(() => {
    if (open) {
      const init = fromTask(task, defaults)
      setF(init.kind === 'habit' && !init.recur ? { ...init, recur: 'daily' } : init)
      setMore(false)
      api.goals('active').then(setGoals).catch(() => setGoals([]))
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, task?.id])

  const isNew = !task
  const k = f.kind
  const problem =
    !f.title.trim() ? 'Give it a title.'
      : k === 'habit' && !f.recur ? 'A habit needs a repeat rule.'
        : k === 'task' && (!f.due_date || !f.due_time) ? 'A task needs a date and a time.'
          : null

  const save = async () => {
    if (problem) return
    setBusy(true)
    const orig = fromTask(task)
    const body: TaskInput = {}
    const strKeys = ['kind', 'title', 'notes', 'area', 'due_date', 'due_time', 'recur', 'do_date'] as const
    for (const key of strKeys) {
      if (isNew ? f[key] : f[key] !== orig[key]) (body as Record<string, unknown>)[key] = f[key] // '' clears on edit
    }
    if (isNew ? f.remind_at : f.remind_at !== orig.remind_at) body.remind_at = fromLocalInput(f.remind_at)
    if (isNew || f.priority !== orig.priority) body.priority = f.priority
    if (isNew ? f.goal_id : f.goal_id !== orig.goal_id) body.goal_id = f.goal_id
    if (isNew ? f.weight !== null : f.weight !== orig.weight) body.weight = f.weight === null ? -1 : f.weight // -1 → Alfred re-weighs
    if (isNew ? f.estimate : f.estimate !== orig.estimate) body.estimate_min = Math.max(0, parseInt(f.estimate, 10) || 0) // 0 clears
    const noun = KIND_INFO[k].noun
    const r = isNew
      ? await act(() => api.createTask(body), (t) => `Very good, ${sir} — “${t.title}” added.`)
      : Object.keys(body).length
        ? await act(() => api.updateTask(task.id, body), `The ${noun} is updated.`)
        : true
    setBusy(false)
    if (r) onClose()
  }

  const snooze = async (opts: { minutes?: number; until?: string }, label: string) => {
    if (!task) return
    if (await act(() => api.snoozeTask(task.id, opts), `Snoozed ${label}`)) onClose()
  }

  const dateChips = (field: 'due_date' | 'do_date', withSat = false) => (
    <div className="mt-1.5 flex flex-wrap gap-1.5">
      {([['Today', today], ['Tomorrow', addDays(today, 1)], ...(withSat ? [['Saturday', nextDow(today, 5)]] : [['Next week', addDays(today, 7)]])] as [string, string][]).map(([l, d]) => (
        <button key={l} type="button" className="chip" aria-pressed={f[field] === d} onClick={() => set(field, f[field] === d ? '' : d)}>{l}</button>
      ))}
      {f[field] && <button type="button" className="chip" onClick={() => set(field, '')}>Clear</button>}
    </div>
  )

  const estimateField = (
    <div>
      <label className="field-label" htmlFor="task-estimate">Estimate</label>
      <div className="flex flex-wrap items-center gap-1.5">
        <div className="relative w-28">
          <input id="task-estimate" className="input !pr-12" type="number" inputMode="numeric" min={0} step={5} placeholder="—"
            value={f.estimate} onChange={(e) => set('estimate', e.target.value)} />
          <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[13px] text-muted">min</span>
        </div>
        {[15, 30, 60, 90, 120].map((m) => (
          <button key={m} type="button" className="chip" aria-pressed={f.estimate === String(m)} onClick={() => set('estimate', f.estimate === String(m) ? '' : String(m))}>
            {m < 60 ? `${m}m` : `${m / 60}h`.replace('1.5h', '1½h')}
          </button>
        ))}
      </div>
    </div>
  )

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isNew ? `New ${KIND_INFO[k].noun}` : `Edit ${KIND_INFO[k].noun}`}
      footer={
        <>
          {!isNew && (
            <>
              <ConfirmButton label="Delete" onConfirm={async () => { if (await act(() => api.deleteTask(task.id), 'Deleted')) onClose() }}>
                <Icon name="trash" size={16} /> Delete
              </ConfirmButton>
              {task.status === 'open' ? (
                <button className="btn btn-sm btn-ghost" onClick={async () => { if (await act(() => api.setTaskStatus(task.id, 'dropped'), `Dropped “${task.title}”`)) onClose() }}>
                  Drop
                </button>
              ) : (
                <button className="btn btn-sm btn-ghost" onClick={async () => { if (await act(() => api.setTaskStatus(task.id, 'open'), 'Reopened')) onClose() }}>
                  Reopen
                </button>
              )}
            </>
          )}
          <div className="flex-1" />
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn btn-primary" onClick={save} disabled={busy || !!problem} title={problem ?? undefined}>
            {isNew ? `Add ${KIND_INFO[k].noun}` : 'Save'}
          </button>
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
        <fieldset>
          <legend className="field-label">What sort of thing is it?</legend>
          <div className="grid grid-cols-3 gap-2" role="radiogroup">
            {(Object.keys(KIND_INFO) as TaskKind[]).map((kk) => (
              <button
                key={kk}
                type="button"
                role="radio"
                aria-checked={k === kk}
                onClick={() => setF((x) => forKind(x, kk))}
                className={cx('kind-card rounded-xl border px-2 py-2.5 text-center transition-all', k === kk ? 'kind-card-on' : 'border-line bg-sunk text-muted hover:text-ink')}
              >
                <div className="text-[20px] leading-none" aria-hidden="true">{KIND_INFO[kk].icon}</div>
                <div className="mt-1 font-serif text-[16px] font-semibold">{KIND_INFO[kk].label}</div>
              </button>
            ))}
          </div>
          <p className="mt-1.5 text-[12.5px] italic text-muted">{KIND_INFO[k].blurb}</p>
        </fieldset>

        <Field label="Title">
          <input className="input !text-[17px] font-medium" value={f.title} onChange={(e) => set('title', e.target.value)}
            placeholder={k === 'habit' ? 'Take vitamins' : k === 'task' ? 'Dentist appointment' : 'Fix the garden gate'} autoFocus />
        </Field>

        {k === 'habit' && (
          <>
            <RepeatPicker value={f.recur} onChange={(r) => set('recur', r)} />
            <div className="grid grid-cols-2 gap-3">
              <Field label="Preferred time (optional)">
                <input className="input" type="time" value={f.due_time} onChange={(e) => set('due_time', e.target.value)} />
              </Field>
              <Field label={isNew ? 'Starting' : 'Next on'}>
                <input className="input" type="date" value={f.due_date} onChange={(e) => set('due_date', e.target.value)} />
              </Field>
            </div>
          </>
        )}

        {k === 'task' && (
          <>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Date"><input className="input" type="date" value={f.due_date} onChange={(e) => set('due_date', e.target.value)} /></Field>
              <Field label="Time"><input className="input" type="time" value={f.due_time} onChange={(e) => set('due_time', e.target.value)} /></Field>
            </div>
            <div className="-mt-2">{dateChips('due_date')}</div>
            <RepeatPicker value={f.recur} onChange={(r) => set('recur', r)} />
          </>
        )}

        {k === 'todo' && (
          <>
            {estimateField}
            <div className="grid gap-3 sm:grid-cols-2">
              <div>
                <Field label="Plan for (optional)">
                  <input className="input" type="date" value={f.do_date} onChange={(e) => set('do_date', e.target.value)} />
                </Field>
                {dateChips('do_date', true)}
              </div>
              <div>
                <Field label="Deadline (optional)">
                  <input className="input" type="date" value={f.due_date} onChange={(e) => set('due_date', e.target.value)} />
                </Field>
                {f.due_date && <p className="mt-1 text-[12px] text-muted">Must be done by {fmtShort(f.due_date)}.</p>}
              </div>
            </div>
          </>
        )}

        <ImportanceField
          weight={f.weight}
          original={task?.weight ?? null}
          fallback={effectiveWeight({ weight: null, priority: f.priority })}
          onChange={(w) => set('weight', w)}
        />

        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Area"><AreaSelect value={f.area} onChange={(v) => set('area', v)} /></Field>
          <Field label="Goal">
            <select className="input" value={f.goal_id} onChange={(e) => set('goal_id', Number(e.target.value))}>
              <option value={0}>No goal</option>
              {goals.map((g) => <option key={g.id} value={g.id}>{g.area_icon} {g.title}</option>)}
              {task?.goal_id && !goals.some((g) => g.id === task.goal_id) && <option value={task.goal_id}>{task.goal}</option>}
            </select>
          </Field>
        </div>

        <Field label="Notes">
          <textarea className="input" rows={2} value={f.notes} onChange={(e) => set('notes', e.target.value)} placeholder="Details, links, context…" />
        </Field>

        <button type="button" className="inline-flex items-center gap-1 text-[13px] font-medium text-muted hover:text-ink" aria-expanded={more} onClick={() => setMore(!more)}>
          <Icon name="chevron" size={14} className={cx('transition-transform', more && 'rotate-90')} />More options
        </button>
        {more && (
          <div className="space-y-4">
            {k !== 'todo' && estimateField}
            <div>
              <span className="field-label">Priority flag</span>
              <Segmented
                label="Priority"
                value={String(f.priority) as '1' | '2' | '3'}
                onChange={(v) => set('priority', Number(v))}
                options={[{ value: '1', label: 'High' }, { value: '2', label: 'Normal' }, { value: '3', label: 'Low' }]}
              />
            </div>
            {k !== 'todo' && (
              <Field label="Reminder" hint="Alfred pings you on Telegram at this time. Setting a time also sets a reminder.">
                <div className="flex gap-2">
                  <input className="input" type="datetime-local" value={f.remind_at} onChange={(e) => set('remind_at', e.target.value)} />
                  {f.remind_at && <button type="button" className="btn btn-ghost" onClick={() => set('remind_at', '')}>Clear</button>}
                </div>
              </Field>
            )}
          </div>
        )}

        {!isNew && task.status === 'open' && k === 'task' && (
          <div>
            <span className="field-label">Snooze</span>
            <div className="flex flex-wrap gap-1.5">
              <button type="button" className="chip" onClick={() => snooze({ minutes: 60 }, '1 hour')}><Icon name="clock" size={14} />1 hour</button>
              <button type="button" className="chip" onClick={() => snooze({ minutes: 180 }, '3 hours')}>3 hours</button>
              <button type="button" className="chip" onClick={() => snooze({ until: 'tomorrow 09:00' }, 'until tomorrow 9am')}>Tomorrow 9am</button>
              <button type="button" className="chip" onClick={() => snooze({ until: 'mon 09:00' }, 'until Monday')}>Monday</button>
            </div>
          </div>
        )}
        {problem && f.title.trim() && <p className="text-[12.5px] text-bad">{problem}</p>}
        <button type="submit" className="hidden" />
      </form>
    </Modal>
  )
}

function ImportanceField({ weight, original, fallback, onChange }: { weight: number | null; original: number | null; fallback: number; onChange: (w: number | null) => void }) {
  const shown = weight ?? fallback
  const auto = weight === null
  return (
    <div>
      <div className="mb-1 flex items-center justify-between gap-2">
        <label className="field-label !mb-0" htmlFor="task-weight">Importance</label>
        <span className="flex items-center gap-2 text-[13px]">
          <ImportanceBar weight={auto ? null : weight} showEmpty size="md" />
          <span className={cx('font-semibold tabular-nums', auto ? 'text-muted' : 'text-ink')}>{auto ? 'Auto' : `${weight!.toFixed(2)} · ${weightLabel(weight!)}`}</span>
        </span>
      </div>
      <input
        id="task-weight"
        type="range"
        min={0}
        max={1}
        step={0.05}
        value={shown}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-valuetext={auto ? 'Let Alfred decide' : `${shown.toFixed(2)}, ${weightLabel(shown)}`}
        className={cx('w-full accent-[var(--brass)]', auto && 'opacity-45')}
      />
      <div className="relative mt-0.5 h-7">
        {WEIGHT_STEPS.map((s) => (
          <button
            key={s.v}
            type="button"
            onClick={() => onChange(s.v)}
            aria-pressed={!auto && Math.abs(shown - s.v) < 0.001}
            className={cx(
              'absolute top-0 -translate-x-1/2 whitespace-nowrap rounded-md px-1 py-0.5 text-[11px] font-medium transition-colors',
              !auto && Math.abs(shown - s.v) < 0.001 ? 'bg-accent-soft text-accent' : 'text-muted hover:text-ink',
            )}
            style={{ left: `clamp(28px, ${s.v * 100}%, calc(100% - 22px))` }}
          >
            {s.label}
          </button>
        ))}
      </div>
      <div className="mt-1 flex flex-wrap items-center justify-between gap-2 text-[12px] text-muted">
        <span>
          {auto
            ? original === null
              ? `Not weighted yet — Alfred will weigh it soon (ranked as ${weightLabel(fallback).toLowerCase()} until then).`
              : 'Alfred will re-weigh this task.'
            : weight === original
              ? 'Alfred weighs new tasks automatically; adjust if it got it wrong.'
              : 'Your setting — the planner ranks by this.'}
        </span>
        {!auto && (
          <button type="button" className="font-medium text-accent hover:underline" onClick={() => onChange(null)}>
            Let Alfred decide
          </button>
        )}
      </div>
    </div>
  )
}
