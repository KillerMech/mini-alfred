import { useEffect, useState } from 'react'
import { api } from '../api'
import type { Anchor, AnchorInput } from '../types'
import { useAct, useData } from '../state'
import { ConfirmButton, Empty, Field, Modal, Segmented } from './ui'
import { AreaSelect } from './AreaSelect'
import { Icon } from './Icon'
import { DAYS, DAY_LABEL, DAY_NAME } from '../lib/recur'
import { cloth, describeDays, spanLabel } from '../lib/schedule'
import { cx } from '../lib/format'
import { fmtShort } from '../lib/dates'

/** "Fixed commitments" manager: list + inline add/edit. `editId` opens straight into editing one anchor. */
export function AnchorsManager({ open, onClose, anchors, editId }: { open: boolean; onClose: () => void; anchors: Anchor[]; editId?: number | null }) {
  const [editing, setEditing] = useState<Anchor | 'new' | null>(null)
  useEffect(() => {
    if (open) setEditing(editId ? anchors.find((a) => a.id === editId) ?? null : null)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, editId])

  const recurring = anchors.filter((a) => !a.date)
  const oneOff = anchors.filter((a) => a.date)
  return (
    <Modal open={open} onClose={onClose} title="Fixed commitments" wide>
      <p className="-mt-1 mb-4 text-[14px] text-muted">
        Work hours, school runs, the gym class you never miss. Alfred plans around these.
      </p>
      {editing ? (
        <AnchorForm anchor={editing === 'new' ? null : editing} onDone={() => setEditing(null)} />
      ) : (
        <button className="btn btn-primary mb-4 w-full sm:w-auto" onClick={() => setEditing('new')}><Icon name="plus" size={17} />Add commitment</button>
      )}
      {!editing && anchors.length === 0 && (
        <Empty icon="📌" title="No fixed commitments yet">Add your work hours first — e.g. “Work, weekdays 9–5, area Business”.</Empty>
      )}
      {!editing && recurring.length > 0 && <AnchorList title="Recurring" items={recurring} onEdit={setEditing} />}
      {!editing && oneOff.length > 0 && <AnchorList title="One-off" items={oneOff} onEdit={setEditing} />}
    </Modal>
  )
}

function AnchorList({ title, items, onEdit }: { title: string; items: Anchor[]; onEdit: (a: Anchor) => void }) {
  const act = useAct()
  const { areas } = useData()
  return (
    <section className="mb-4">
      <h3 className="label mb-1">{title}</h3>
      <ul className="divide-y divide-line">
        {items.map((a) => {
          const raw = a.area_color ?? areas.find((x) => x.id === a.area_id)?.color
          const color = raw ? cloth(raw) : undefined
          return (
            <li key={a.id} className={cx('flex items-center gap-3 py-2.5', !a.active && 'opacity-55')}>
              <span className="h-9 w-1 shrink-0 rounded-full" style={{ background: color ?? 'var(--line-2)' }} aria-hidden="true" />
              <div className="min-w-0 flex-1">
                <div className="truncate font-medium text-ink">{a.title}{!a.active && <span className="ml-2 text-[12px] font-normal text-muted">paused</span>}</div>
                <div className="text-[12.5px] text-muted">
                  {a.date ? fmtShort(a.date) : describeDays(a.days)} · {spanLabel(a.start, a.end)}
                  {a.area && <> · {a.area_icon} {a.area} <span className="hidden sm:inline">(its tasks can go inside)</span></>}
                </div>
                {a.skips?.length > 0 && (
                  <div className="mt-1 flex flex-wrap items-center gap-1">
                    <span className="text-[11.5px] text-muted">Off:</span>
                    {a.skips.map((d) => (
                      <button
                        key={d}
                        className="inline-flex items-center gap-1 rounded-full border border-line bg-sunk px-2 py-0.5 text-[11.5px] text-ink-2 hover:border-bad hover:text-bad"
                        onClick={() => act(() => api.unskipAnchor(a.id, d), `“${a.title}” is back on for ${fmtShort(d)}.`)}
                        aria-label={`Put ${a.title} back on ${fmtShort(d)}`}
                        title="Put it back on"
                      >
                        {fmtShort(d)} <Icon name="x" size={10} />
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <button
                className="btn btn-sm btn-ghost"
                onClick={() => act(() => api.updateAnchor(a.id, { active: !a.active }), a.active ? `Paused “${a.title}”` : `Resumed “${a.title}”`)}
              >
                {a.active ? 'Pause' : 'Resume'}
              </button>
              <button className="icon-btn" onClick={() => onEdit(a)} aria-label={`Edit ${a.title}`}><Icon name="edit" size={17} /></button>
              <ConfirmButton className="icon-btn" label={`Delete ${a.title}`} confirmText="Delete?" onConfirm={() => act(() => api.deleteAnchor(a.id), `Deleted “${a.title}”`)}>
                <Icon name="trash" size={17} />
              </ConfirmButton>
            </li>
          )
        })}
      </ul>
    </section>
  )
}

function AnchorForm({ anchor, onDone }: { anchor: Anchor | null; onDone: () => void }) {
  const act = useAct()
  const { today } = useData()
  const [title, setTitle] = useState(anchor?.title ?? '')
  const [area, setArea] = useState(anchor?.area ?? '')
  const [mode, setMode] = useState<'recurring' | 'once'>(anchor?.date ? 'once' : 'recurring')
  const [days, setDays] = useState<string[]>(anchor?.days?.split(',') ?? ['mon', 'tue', 'wed', 'thu', 'fri'])
  const [date, setDate] = useState(anchor?.date ?? today)
  const [start, setStart] = useState(anchor?.start ?? '09:00')
  const [end, setEnd] = useState(anchor?.end ?? '17:00')
  const [busy, setBusy] = useState(false)
  const valid = title.trim() && start && end && end > start && (mode === 'once' ? !!date : days.length > 0)

  const save = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!valid) return
    setBusy(true)
    const dayStr = DAYS.filter((d) => days.includes(d)).join(',')
    const body: AnchorInput = { title: title.trim(), start, end, area }
    if (mode === 'once') { body.date = date; if (anchor?.days) body.days = '' }
    else { body.days = dayStr; if (anchor?.date) body.date = '' }
    if (!anchor && !area) delete body.area
    const r = anchor
      ? await act(() => api.updateAnchor(anchor.id, body), 'Commitment saved')
      : await act(() => api.createAnchor(body), (a) => `Added “${a.title}”`)
    setBusy(false)
    if (r) onDone()
  }

  const preset = (d: string[]) => setDays(d)
  return (
    <form onSubmit={save} className="mb-5 space-y-4 rounded-2xl bg-sunk p-4">
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label="Title"><input className="input !bg-card" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Work" autoFocus /></Field>
        <Field label="Area (optional)" hint="Tag with an area to let that area’s tasks be scheduled inside, e.g. Work → Business. Leave empty to block the time completely.">
          <AreaSelect value={area} onChange={setArea} noneLabel="None — fully blocked" />
        </Field>
      </div>
      <div>
        <Segmented<'recurring' | 'once'>
          label="Repeat"
          value={mode}
          onChange={setMode}
          options={[{ value: 'recurring', label: 'Repeats weekly' }, { value: 'once', label: 'One-off' }]}
        />
      </div>
      {mode === 'recurring' ? (
        <div>
          <div className="flex flex-wrap gap-1.5" role="group" aria-label="Days">
            {DAYS.map((d) => {
              const on = days.includes(d)
              return (
                <button key={d} type="button" aria-pressed={on} aria-label={DAY_NAME[d]}
                  onClick={() => setDays(on ? days.filter((x) => x !== d) : [...days, d])}
                  className={cx('h-10 w-10 rounded-full text-[13px] font-semibold transition-colors', on ? 'bg-accent text-accent-ink' : 'bg-card text-muted hover:text-ink')}>
                  {DAY_LABEL[d]}
                </button>
              )
            })}
          </div>
          <div className="mt-2 flex flex-wrap gap-1.5">
            <button type="button" className="chip" onClick={() => preset(['mon', 'tue', 'wed', 'thu', 'fri'])}>Weekdays</button>
            <button type="button" className="chip" onClick={() => preset(['sat', 'sun'])}>Weekends</button>
            <button type="button" className="chip" onClick={() => preset([...DAYS])}>Every day</button>
          </div>
        </div>
      ) : (
        <Field label="Date"><input className="input !bg-card" type="date" value={date} onChange={(e) => setDate(e.target.value)} /></Field>
      )}
      <div className="grid grid-cols-2 gap-3">
        <Field label="Start"><input className="input !bg-card" type="time" step={300} value={start} onChange={(e) => setStart(e.target.value)} /></Field>
        <Field label="End"><input className="input !bg-card" type="time" step={300} value={end} onChange={(e) => setEnd(e.target.value)} /></Field>
      </div>
      {start && end && end <= start && <p className="-mt-2 text-[12px] text-bad">End must be after start.</p>}
      <div className="flex justify-end gap-2">
        <button type="button" className="btn" onClick={onDone}>Cancel</button>
        <button className="btn btn-primary" disabled={busy || !valid}>{anchor ? 'Save' : 'Add'}</button>
      </div>
    </form>
  )
}
