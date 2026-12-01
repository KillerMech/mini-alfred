import { useEffect, useState } from 'react'
import { api } from '../api'
import type { BlockInput, BlockKind, BlockStatus, Task } from '../types'
import { useAct, useToast, useData } from '../state'
import { ConfirmButton, Field, Modal } from './ui'
import { Icon } from './Icon'
import { ImportanceBar } from './Importance'
import { weightLabel } from '../lib/weight'
import { fmtMin, fmtDuration, KIND_META, KINDS, toMin, type TBlock } from '../lib/schedule'
import { cx } from '../lib/format'
import { fmtShort } from '../lib/dates'

interface Form { title: string; date: string; start: string; end: string; kind: BlockKind; notes: string; task_id: number }

export function BlockEditor({ open, block, defaults, onClose, onOpenTask, onEditAnchor }: {
  open: boolean
  block: TBlock | null
  defaults?: { date: string; start: string; end: string }
  onClose: () => void
  onOpenTask?: (taskId: number) => void
  onEditAnchor?: (anchorId: number) => void
}) {
  const act = useAct()
  const toast = useToast()
  const { bump } = useData()
  const [tasks, setTasks] = useState<Task[]>([])
  const [busy, setBusy] = useState(false)
  const init = (): Form => ({
    title: block?.title ?? '',
    date: block?.date ?? defaults?.date ?? '',
    start: block?.start ?? defaults?.start ?? '09:00',
    end: block?.end ?? defaults?.end ?? '10:00',
    kind: (block?.kind as BlockKind) ?? 'task',
    notes: block?.notes ?? '',
    task_id: block?.task_id ?? 0,
  })
  const [f, setF] = useState<Form>(init)
  const set = <K extends keyof Form>(k: K, v: Form[K]) => setF((x) => ({ ...x, [k]: v }))

  useEffect(() => {
    if (!open) return
    setF(init())
    api.tasks('open').then(setTasks).catch(() => setTasks([]))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, block?.id, defaults?.date, defaults?.start])

  const isNew = !block
  const dur = toMin(f.end) - toMin(f.start)
  const valid = f.title.trim() && f.date && f.start && f.end && dur > 0

  // Moving the start keeps the duration (mirrors the backend).
  const setStart = (v: string) => {
    if (!v) return set('start', v)
    const d = toMin(f.end) - toMin(f.start)
    setF((x) => ({ ...x, start: v, end: d > 0 ? fmtMin(toMin(v) + d) : x.end }))
  }

  const linkTask = (id: number) => {
    const t = tasks.find((x) => x.id === id)
    setF((x) => ({
      ...x,
      task_id: id,
      title: t && (!x.title.trim() || isNew) ? t.title : x.title,
      kind: t ? (t.recur_text && x.kind === 'habit' ? 'habit' : 'task') : x.kind,
      end: t?.estimate_min && isNew ? fmtMin(toMin(x.start) + t.estimate_min) : x.end,
    }))
  }

  const save = async () => {
    if (!valid) return
    setBusy(true)
    let ok
    if (isNew) {
      const body: BlockInput = { date: f.date, start: f.start, end: f.end, title: f.title.trim(), kind: f.kind, notes: f.notes }
      if (f.task_id) body.task_id = f.task_id
      ok = await act(() => api.createBlock(body), 'Block added')
    } else {
      const o = init()
      const body: BlockInput = {}
      if (f.title !== o.title) body.title = f.title.trim()
      if (f.date !== o.date) body.date = f.date
      if (f.start !== o.start) body.start = f.start
      if (f.end !== o.end) body.end = f.end
      if (f.kind !== o.kind) body.kind = f.kind
      if (f.notes !== o.notes) body.notes = f.notes
      if (f.task_id !== o.task_id) body.task_id = f.task_id
      ok = Object.keys(body).length ? await act(() => api.updateBlock(block.id, body), 'Saved') : true
    }
    setBusy(false)
    if (ok) onClose()
  }

  const setStatus = async (s: BlockStatus) => {
    if (!block) return
    try {
      const r = await api.setBlockStatus(block.id, s)
      toast(r.message ?? (s === 'done' ? `✓ ${block.title}` : s === 'skipped' ? `Skipped ${block.title}` : 'Back to planned'), s === 'skipped' ? 'info' : 'good')
      bump()
      onClose()
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
    }
  }

  const linked = tasks.find((t) => t.id === f.task_id)

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isNew ? 'New block' : 'Edit block'}
      footer={
        <>
          {!isNew && (
            <ConfirmButton label="Delete block" onConfirm={async () => { if (await act(() => api.deleteBlock(block.id), 'Block removed')) onClose() }}>
              <Icon name="trash" size={16} /> Delete
            </ConfirmButton>
          )}
          <div className="flex-1" />
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn btn-primary" disabled={busy || !valid} onClick={save}>{isNew ? 'Add block' : 'Save'}</button>
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
        {!isNew && block.kind !== 'anchor' && (
          <div className="flex flex-wrap items-center gap-2 rounded-2xl bg-sunk p-2">
            <span className="px-2 text-[13px] text-muted">
              {block.status === 'done' ? '✓ Done' : block.status === 'skipped' ? 'Skipped' : 'Planned'}
            </span>
            <div className="flex-1" />
            {block.status !== 'done' && (
              <button type="button" className="btn btn-sm btn-primary" onClick={() => setStatus('done')}>
                <Icon name="check" size={15} />{block.task_id ? 'Done (completes task)' : 'Done'}
              </button>
            )}
            {block.status !== 'skipped' && <button type="button" className="btn btn-sm" onClick={() => setStatus('skipped')}>Skip</button>}
            {block.status !== 'planned' && <button type="button" className="btn btn-sm btn-ghost" onClick={() => setStatus('planned')}>Undo</button>}
          </div>
        )}
        {!isNew && block.anchor_id && onEditAnchor && (
          <p className="rounded-2xl bg-sunk px-3 py-2 text-[13px] text-muted">
            📌 This block comes from a fixed commitment. Changes here affect only {fmtShort(block.date)}.{' '}
            <button type="button" className="font-medium text-accent underline" onClick={() => onEditAnchor(block.anchor_id!)}>Edit the commitment</button>
          </p>
        )}
        <Field label="Title">
          <input className="input !text-[17px] font-medium" value={f.title} onChange={(e) => set('title', e.target.value)} placeholder="Deep work: proposal draft" autoFocus={isNew} />
        </Field>
        <div className="grid grid-cols-3 gap-2">
          <Field label="Date"><input className="input !px-2" type="date" value={f.date} onChange={(e) => set('date', e.target.value)} /></Field>
          <Field label="Start"><input className="input !px-2" type="time" step={300} value={f.start} onChange={(e) => setStart(e.target.value)} /></Field>
          <Field label="End"><input className="input !px-2" type="time" step={300} value={f.end} onChange={(e) => set('end', e.target.value)} /></Field>
        </div>
        <p className={cx('-mt-2 text-[12px]', dur > 0 ? 'text-muted' : 'text-bad')}>{dur > 0 ? fmtDuration(dur) : 'End must be after start'}</p>
        <fieldset>
          <legend className="field-label">Kind</legend>
          <div className="flex flex-wrap gap-1.5">
            {KINDS.map((k) => (
              <button key={k} type="button" className="chip" aria-pressed={f.kind === k} onClick={() => set('kind', k)}>
                <span className="h-2 w-2 rounded-full" style={{ background: KIND_META[k].color }} aria-hidden="true" />
                {KIND_META[k].label}
              </button>
            ))}
          </div>
        </fieldset>
        <Field
          label="Linked task"
          hint={f.task_id ? (
            <span className="flex flex-wrap items-center gap-2">
              {linked && linked.weight !== null && (
                <span className="inline-flex items-center gap-1.5"><ImportanceBar weight={linked.weight} /> {weightLabel(linked.weight)} ({linked.weight.toFixed(2)}) ·</span>
              )}
              Marking this block done also completes the task.
            </span>
          ) : undefined}
        >
          <div className="flex gap-2">
            <select className="input" value={f.task_id} onChange={(e) => linkTask(Number(e.target.value))}>
              <option value={0}>None</option>
              {tasks.map((t) => <option key={t.id} value={t.id}>{t.area_icon ?? ''} {t.title}{t.estimate_min ? ` (~${t.estimate_min}m)` : ''}</option>)}
              {f.task_id > 0 && !linked && <option value={f.task_id}>{block?.title ?? `Task #${f.task_id}`}</option>}
            </select>
            {f.task_id > 0 && onOpenTask && (
              <button type="button" className="btn shrink-0" onClick={() => onOpenTask(f.task_id)}>Open task</button>
            )}
          </div>
        </Field>
        <Field label="Notes">
          <textarea className="input" rows={2} value={f.notes} onChange={(e) => set('notes', e.target.value)} placeholder="Optional" />
        </Field>
        <button type="submit" className="hidden" />
      </form>
    </Modal>
  )
}
