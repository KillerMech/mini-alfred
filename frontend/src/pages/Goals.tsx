import { useEffect, useState } from 'react'
import { cloth } from '../lib/schedule'
import { api } from '../api'
import type { Goal, GoalInput, GoalStatus, Metric } from '../types'
import { useAct, useData, useSir } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, ConfirmButton, Empty, ErrorNote, Field, Modal, PageHeader, ProgressBar, ProgressRing, Segmented, Skeleton } from '../components/ui'
import { AreaSelect } from '../components/AreaSelect'
import { Icon } from '../components/Icon'
import { fmtMonthDay } from '../lib/dates'
import { cx, fmtNum } from '../lib/format'

export default function Goals() {
  const sir = useSir()
  const { version } = useData()
  const [status, setStatus] = useState<GoalStatus>('active')
  const { data, error, loading, reload } = useLoad(() => api.goals(status), [status, version])
  const [editing, setEditing] = useState<Goal | null>(null)
  const [creating, setCreating] = useState(false)
  const [celebrate, setCelebrate] = useState<number | null>(null)

  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="The bigger picture"
        title="Goals"
        subtitle={`Where you’re headed, ${sir}, and why it matters.`}
        action={<button className="btn btn-primary" onClick={() => setCreating(true)}><Icon name="plus" size={18} />New goal</button>}
      />
      <div className="mb-5">
        <Segmented<GoalStatus>
          label="Goal status"
          value={status}
          onChange={setStatus}
          options={[
            { value: 'active', label: 'Active' },
            { value: 'paused', label: 'Paused' },
            { value: 'done', label: 'Achieved' },
            { value: 'dropped', label: 'Dropped' },
          ]}
        />
      </div>

      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <div className="grid gap-4 md:grid-cols-2"><Skeleton className="h-56" /><Skeleton className="h-56" /></div>}
      {data && data.length === 0 && (
        <Card className="p-4">
          {status === 'active' ? (
            <Empty icon="🎯" title="No active goals">
              Pick one thing you’d be proud of in three months. Link it to a metric and Alfred will track progress for you.
            </Empty>
          ) : status === 'done' ? (
            <Empty icon="🏔️" title="Summits ahead">Achieved goals will be celebrated here.</Empty>
          ) : (
            <Empty icon="🍃" title={`No ${status} goals`} />
          )}
        </Card>
      )}

      <div className="grid gap-4 md:grid-cols-2">
        {data?.map((g) => (
          <GoalCard key={g.id} g={g} onEdit={() => setEditing(g)} celebrating={celebrate === g.id} onDone={() => { setCelebrate(g.id); setTimeout(() => setCelebrate(null), 2500) }} />
        ))}
      </div>

      <GoalEditor open={creating || !!editing} goal={editing} onClose={() => { setCreating(false); setEditing(null) }} />
    </div>
  )
}

function GoalCard({ g, onEdit, onDone, celebrating }: { g: Goal; onEdit: () => void; onDone: () => void; celebrating: boolean }) {
  const act = useAct()
  const color = g.area_color ? cloth(g.area_color) : 'var(--brass)'
  const pct = g.pct ?? 0
  const setStatus = async (s: GoalStatus, msg: string) => {
    if (s === 'done') onDone()
    await new Promise((r) => setTimeout(r, s === 'done' ? 900 : 0))
    await act(() => api.updateGoal(g.id, { status: s }), msg)
  }
  return (
    <article className={cx('card relative overflow-hidden p-5 transition-transform', celebrating && 'scale-[1.01]')}>
      <div className="absolute inset-y-0 left-0 w-1" style={{ background: color }} aria-hidden="true" />
      {celebrating && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center gap-3 text-3xl" aria-hidden="true">
          {['🎉', '✨', '🏆', '✨', '🎉'].map((e, i) => (
            <span key={i} style={{ animation: `celebrate 1.6s ${i * 0.08}s ease-out both` }}>{e}</span>
          ))}
        </div>
      )}
      <div className="flex items-start gap-4">
        <ProgressRing pct={g.status === 'done' ? 100 : pct} color={color} size={68}>
          {g.status === 'done' ? '🏆' : `${pct}%`}
        </ProgressRing>
        <div className="min-w-0 flex-1">
          {g.area && <div className="label" style={{ color }}>{g.area_icon} {g.area}</div>}
          <h2 className="mt-0.5 text-[20px] leading-snug text-ink">{g.title}</h2>
          {g.why && <p className="mt-1 font-serif text-[14.5px] italic leading-snug text-muted">“{g.why}”</p>}
        </div>
      </div>

      <dl className="mt-4 grid grid-cols-2 gap-3 text-[13px]">
        {g.metric && (
          <div className="col-span-2 rounded-xl bg-sunk px-3 py-2.5">
            <dt className="label">{g.metric}</dt>
            <dd className="mt-0.5 flex items-baseline gap-1.5 text-ink">
              <span className="text-muted">{fmtNum(g.start_value)}</span>
              <span className="text-muted">→</span>
              <span className="font-serif text-[20px]">{fmtNum(g.current)}</span>
              <span className="text-muted">→</span>
              <span className="font-semibold">{fmtNum(g.target_value)}</span>
              <span className="text-muted">{g.metric_unit}</span>
            </dd>
            <ProgressBar pct={pct} color={color} className="mt-2" label={`${g.title} progress`} />
          </div>
        )}
        {g.target_date && (
          <div>
            <dt className="label">Target</dt>
            <dd className="mt-0.5 text-ink">
              {fmtMonthDay(g.target_date)}
              {g.days_left != null && g.status === 'active' && (
                <span className={cx('ml-1.5', g.days_left < 0 ? 'text-bad' : g.days_left < 14 ? 'text-accent' : 'text-muted')}>
                  · {g.days_left < 0 ? `${-g.days_left}d past` : g.days_left === 0 ? 'today' : `${g.days_left}d left`}
                </span>
              )}
            </dd>
          </div>
        )}
        {g.task_total > 0 && (
          <div>
            <dt className="label">Tasks</dt>
            <dd className="mt-0.5 text-ink">{g.task_done} of {g.task_total} done</dd>
          </div>
        )}
      </dl>

      <div className="mt-4 flex flex-wrap items-center gap-1.5 border-t border-line pt-3">
        <button className="btn btn-sm btn-ghost" onClick={onEdit}><Icon name="edit" size={15} />Edit</button>
        {g.status === 'active' && (
          <>
            <button className="btn btn-sm btn-ghost text-good" onClick={() => setStatus('done', `🏆 “${g.title}” achieved. Well done.`)}><Icon name="trophy" size={15} />Achieved</button>
            <button className="btn btn-sm btn-ghost" onClick={() => setStatus('paused', 'Goal paused')}><Icon name="pause" size={15} />Pause</button>
            <button className="btn btn-sm btn-ghost" onClick={() => setStatus('dropped', 'Goal dropped')}>Drop</button>
          </>
        )}
        {g.status !== 'active' && (
          <button className="btn btn-sm btn-ghost" onClick={() => setStatus('active', 'Goal reactivated')}><Icon name="play" size={15} />Make active</button>
        )}
        <div className="flex-1" />
        <ConfirmButton label="Delete goal" onConfirm={() => act(() => api.deleteGoal(g.id), 'Goal deleted')}>
          <Icon name="trash" size={15} />
        </ConfirmButton>
      </div>
    </article>
  )
}

interface Form { title: string; area: string; why: string; target_date: string; metric: string; target_value: string; progress: number }

function GoalEditor({ open, goal, onClose }: { open: boolean; goal: Goal | null; onClose: () => void }) {
  const act = useAct()
  const [metrics, setMetrics] = useState<Metric[]>([])
  const [busy, setBusy] = useState(false)
  const init = (): Form => ({
    title: goal?.title ?? '',
    area: goal?.area ?? '',
    why: goal?.why ?? '',
    target_date: goal?.target_date ?? '',
    metric: goal?.metric ?? '',
    target_value: goal?.target_value != null ? String(goal.target_value) : '',
    progress: goal?.progress ?? goal?.pct ?? 0,
  })
  const [f, setF] = useState<Form>(init)
  const set = <K extends keyof Form>(k: K, v: Form[K]) => setF((x) => ({ ...x, [k]: v }))
  useEffect(() => {
    if (open) {
      setF(init())
      api.metrics().then(setMetrics).catch(() => {})
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, goal?.id])

  const isNew = !goal
  const hasMetric = !!f.metric
  const save = async () => {
    if (!f.title.trim()) return
    setBusy(true)
    const tv = f.target_value.trim() === '' ? undefined : Number(f.target_value)
    let r
    if (isNew) {
      const body: GoalInput = { title: f.title.trim() }
      if (f.area) body.area = f.area
      if (f.why.trim()) body.why = f.why.trim()
      if (f.target_date) body.target_date = f.target_date
      if (f.metric) {
        body.metric = f.metric
        if (tv !== undefined && !Number.isNaN(tv)) body.target_value = tv
      } else body.progress = f.progress
      r = await act(() => api.createGoal(body), '🎯 Goal set. You’ve got this.')
    } else {
      const o = init()
      const body: GoalInput = {}
      if (f.title !== o.title) body.title = f.title.trim()
      if (f.area !== o.area) body.area = f.area
      if (f.why !== o.why) body.why = f.why
      if (f.target_date !== o.target_date) body.target_date = f.target_date
      if (goal.metric && tv !== undefined && !Number.isNaN(tv) && f.target_value !== o.target_value) body.target_value = tv
      if (!goal.metric && f.progress !== o.progress) body.progress = f.progress
      r = Object.keys(body).length ? await act(() => api.updateGoal(goal.id, body), 'Goal updated') : true
    }
    setBusy(false)
    if (r) onClose()
  }

  const unit = metrics.find((m) => m.name === f.metric)?.unit
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isNew ? 'New goal' : 'Edit goal'}
      footer={
        <>
          <div className="flex-1" />
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn btn-primary" disabled={busy || !f.title.trim()} onClick={save}>{isNew ? 'Set goal' : 'Save'}</button>
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
        <Field label="Goal">
          <input className="input !text-[17px] font-medium" value={f.title} onChange={(e) => set('title', e.target.value)} placeholder="e.g. Get to 195 lbs" />
        </Field>
        <Field label="Why it matters" hint="Alfred uses this to keep you motivated.">
          <textarea className="input font-serif italic" rows={2} value={f.why} onChange={(e) => set('why', e.target.value)} placeholder="To keep up with the kids on hikes" />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Area"><AreaSelect value={f.area} onChange={(v) => set('area', v)} /></Field>
          <Field label="Target date">
            <input className="input" type="date" value={f.target_date} onChange={(e) => set('target_date', e.target.value)} />
          </Field>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Linked metric" hint={!isNew ? 'Can’t be changed after creation.' : 'Progress is tracked automatically.'}>
            <select className="input" value={f.metric} disabled={!isNew} onChange={(e) => set('metric', e.target.value)}>
              <option value="">None (manual)</option>
              {metrics.map((m) => <option key={m.id} value={m.name}>{m.area_icon} {m.name}</option>)}
              {f.metric && !metrics.some((m) => m.name === f.metric) && <option value={f.metric}>{f.metric}</option>}
            </select>
          </Field>
          {hasMetric && (
            <Field label={`Target value${unit ? ` (${unit})` : ''}`}>
              <input className="input" type="number" inputMode="decimal" step="any" value={f.target_value} onChange={(e) => set('target_value', e.target.value)} />
            </Field>
          )}
        </div>
        {!hasMetric && (
          <Field label={`Progress — ${f.progress}%`}>
            <input type="range" min={0} max={100} step={5} value={f.progress} onChange={(e) => set('progress', Number(e.target.value))} className="w-full accent-[var(--accent)]" />
          </Field>
        )}
        <button type="submit" className="hidden" />
      </form>
    </Modal>
  )
}
