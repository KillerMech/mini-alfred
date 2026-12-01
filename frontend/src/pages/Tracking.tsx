import { useEffect, useMemo, useState } from 'react'
import { CartesianGrid, Line, LineChart, ReferenceLine, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts'
import { api } from '../api'
import type { Direction, Metric, MetricEntry, MetricInput } from '../types'
import { useAct, useData } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, ConfirmButton, Empty, ErrorNote, Field, Modal, PageHeader, ProgressBar, Segmented, Skeleton } from '../components/ui'
import { AreaSelect } from '../components/AreaSelect'
import { Icon } from '../components/Icon'
import { fmtMonthDay, fmtStamp, fromLocalInput, parseDate } from '../lib/dates'
import { cx, fmtDelta, fmtNum, trendTone } from '../lib/format'

export default function Tracking() {
  const { version } = useData()
  const { data, error, loading, reload } = useLoad(() => api.metrics(), [version])
  const [editing, setEditing] = useState<Metric | null>(null)
  const [creating, setCreating] = useState(false)
  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="Measure what matters"
        title="Tracking"
        subtitle="Small numbers, logged often, tell the real story."
        action={<button className="btn btn-primary" onClick={() => setCreating(true)}><Icon name="plus" size={18} />New metric</button>}
      />
      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <div className="space-y-4"><Skeleton className="h-80" /><Skeleton className="h-80" /></div>}
      {data && data.length === 0 && (
        <Card className="p-4">
          <Empty icon="📈" title="Nothing tracked yet">
            Weight, sleep, steps, savings — create a metric here, or just tell Alfred “Weighed 212 this morning”.
          </Empty>
        </Card>
      )}
      <div className="space-y-5">
        {data?.map((m) => <MetricCard key={m.id} m={m} onEdit={() => setEditing(m)} />)}
      </div>
      <MetricEditor open={creating || !!editing} metric={editing} onClose={() => { setCreating(false); setEditing(null) }} />
    </div>
  )
}

type Range = '30' | '90' | '365' | 'all'

function MetricCard({ m, onEdit }: { m: Metric; onEdit: () => void }) {
  const { version, today } = useData()
  const act = useAct()
  const [range, setRange] = useState<Range>('90')
  const { data: entries } = useLoad(() => api.entries(m.id, range === 'all' ? undefined : Number(range)), [m.id, range, version])
  const [showAll, setShowAll] = useState(false)
  const unit = m.unit ? ` ${m.unit}` : ''
  const t7 = trendTone(m.change_7d, m.direction)
  const t30 = trendTone(m.change_30d, m.direction)

  const sorted = useMemo(() => [...(entries ?? [])].reverse(), [entries])
  const visible = showAll ? sorted : sorted.slice(0, 6)

  return (
    <article className="card p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="label">{m.area_icon} {m.area ?? 'Metric'}{m.remind_time ? ` · nudge ${m.remind_time}` : ''}</div>
          <h2 className="mt-0.5 text-[22px] text-ink">{m.name}</h2>
        </div>
        <div className="flex gap-1">
          <button className="icon-btn" onClick={onEdit} aria-label={`Edit ${m.name}`}><Icon name="edit" size={18} /></button>
          <ConfirmButton className="icon-btn" label={`Delete ${m.name}`} confirmText="Delete?" onConfirm={() => act(() => api.deleteMetric(m.id), `${m.name} deleted`)}>
            <Icon name="trash" size={18} />
          </ConfirmButton>
        </div>
      </div>

      <div className="mt-3 flex flex-wrap items-end gap-x-8 gap-y-3">
        <div>
          <div className="flex items-baseline gap-1.5">
            <span className="font-serif text-[44px] leading-none text-ink">{fmtNum(m.latest)}</span>
            <span className="text-[15px] text-muted">{m.unit}</span>
          </div>
          <div className="mt-1 text-[12.5px] text-muted">{m.latest_at ? fmtStamp(m.latest_at, today) : 'No entries yet'}</div>
        </div>
        <Change label="7 days" v={m.change_7d} tone={t7} unit={m.unit} />
        <Change label="30 days" v={m.change_30d} tone={t30} unit={m.unit} />
        {m.target != null && (
          <div className="min-w-[160px] flex-1">
            <div className="flex justify-between text-[12.5px]">
              <span className="label">Target {fmtNum(m.target)}{unit}</span>
              <span className="font-semibold text-ink-2">{m.pct_to_target ?? 0}%</span>
            </div>
            <ProgressBar pct={m.pct_to_target ?? 0} className="mt-1.5" label={`${m.name} progress to target`} />
            {m.to_target != null && <div className="mt-1 text-[12px] text-muted">{Math.abs(m.to_target) < 0.05 ? 'At target 🎉' : `${fmtNum(Math.abs(m.to_target))}${unit} to go`}</div>}
          </div>
        )}
      </div>

      <div className="mt-5 flex items-center justify-between gap-2">
        <span className="label">Trend</span>
        <Segmented<Range>
          label="Chart range"
          value={range}
          onChange={setRange}
          options={[{ value: '30', label: '30d' }, { value: '90', label: '90d' }, { value: '365', label: '1y' }, { value: 'all', label: 'All' }]}
        />
      </div>
      <div className="mt-2 h-56 md:h-64">
        {entries ? <Chart entries={entries} target={m.target} unit={m.unit} name={m.name} /> : <Skeleton className="h-full" />}
      </div>

      <LogForm m={m} />

      {sorted.length > 0 && (
        <div className="mt-4">
          <div className="label mb-1">Entries {range !== 'all' && `· last ${range} days`}</div>
          <ul className="divide-y divide-line">
            {visible.map((e) => (
              <li key={e.id} className="group flex items-center gap-3 py-2 text-[14px]">
                <span className="w-16 shrink-0 font-semibold tabular-nums text-ink">{fmtNum(e.value, 2)}</span>
                <span className="text-muted">{fmtStamp(e.at, today)}</span>
                {e.note && <span className="min-w-0 truncate italic text-muted">— {e.note}</span>}
                <span className="flex-1" />
                <ConfirmButton className="icon-btn !h-8 !w-8 opacity-60 group-hover:opacity-100" label="Delete entry" confirmText="Delete?" onConfirm={() => act(() => api.deleteEntry(e.id), 'Entry deleted')}>
                  <Icon name="x" size={15} />
                </ConfirmButton>
              </li>
            ))}
          </ul>
          {sorted.length > 6 && (
            <button className="btn btn-sm btn-ghost mt-1" onClick={() => setShowAll(!showAll)}>
              {showAll ? 'Show fewer' : `Show all ${sorted.length}`}
            </button>
          )}
        </div>
      )}
    </article>
  )
}

function Change({ label, v, tone, unit }: { label: string; v: number | null; tone: 'good' | 'bad' | 'flat'; unit: string }) {
  return (
    <div>
      <div className="label">{label}</div>
      <div className={cx('mt-0.5 text-[17px] font-semibold tabular-nums', tone === 'good' ? 'text-good' : tone === 'bad' ? 'text-bad' : 'text-ink-2')}>
        {fmtDelta(v)}{v != null && unit ? <span className="ml-1 text-[13px] font-normal text-muted">{unit}</span> : null}
      </div>
    </div>
  )
}

function Chart({ entries, target, unit, name }: { entries: MetricEntry[]; target: number | null; unit: string; name: string }) {
  const data = entries.map((e) => ({ t: parseDate(e.at).getTime(), v: e.value, at: e.at, note: e.note }))
  if (data.length === 0) {
    return <div className="flex h-full items-center justify-center rounded-2xl bg-sunk text-[14px] text-muted">No entries in this range</div>
  }
  const vals = data.map((d) => d.v).concat(target != null ? [target] : [])
  const lo = Math.min(...vals), hi = Math.max(...vals)
  const pad = (hi - lo) * 0.12 || Math.abs(hi) * 0.02 || 1
  const span = (data[data.length - 1].t - data[0].t) / 86400000
  return (
    <ResponsiveContainer width="100%" height="100%">
      <LineChart data={data} margin={{ top: 8, right: 12, bottom: 0, left: -8 }} accessibilityLayer>
        <defs>
          <linearGradient id="brass-line" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor="#8c6a2f" />
            <stop offset="55%" stopColor="#d4af37" />
            <stop offset="100%" stopColor="#b08d57" />
          </linearGradient>
        </defs>
        <CartesianGrid stroke="var(--line)" strokeDasharray="2 4" vertical={false} />
        <XAxis
          dataKey="t"
          type="number"
          scale="time"
          domain={data.length > 1 ? ['dataMin', 'dataMax'] : [data[0].t - 86400000, data[0].t + 86400000]}
          tickFormatter={(t: number) => {
            const d = new Date(t)
            return span > 300 ? d.toLocaleDateString(undefined, { month: 'short', year: '2-digit' }) : fmtMonthDay(`${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`)
          }}
          tick={{ fill: 'var(--muted)', fontSize: 11 }}
          axisLine={{ stroke: 'var(--line)' }}
          tickLine={false}
          minTickGap={28}
        />
        <YAxis
          domain={[Math.floor((lo - pad) * 10) / 10, Math.ceil((hi + pad) * 10) / 10]}
          tick={{ fill: 'var(--muted)', fontSize: 11 }}
          tickFormatter={(v: number) => fmtNum(v)}
          axisLine={false}
          tickLine={false}
          width={48}
        />
        <Tooltip
          cursor={{ stroke: 'var(--muted)', strokeDasharray: '3 3' }}
          content={({ active, payload }) => {
            if (!active || !payload?.length) return null
            const p = payload[0].payload as (typeof data)[number]
            return (
              <div className="rounded-md border border-brass/50 bg-card px-3 py-2 text-[12.5px] shadow-soft">
                <div className="font-semibold text-ink">{fmtNum(p.v, 2)} {unit}</div>
                <div className="text-muted">{p.at}</div>
                {p.note && <div className="mt-0.5 max-w-[200px] italic text-muted">{p.note}</div>}
              </div>
            )
          }}
        />
        {target != null && (
          <ReferenceLine
            y={target}
            stroke="var(--accent)"
            strokeDasharray="5 5"
            strokeWidth={1.5}
            label={{ value: `Target ${fmtNum(target)}`, position: 'insideTopRight', fill: 'var(--accent)', fontSize: 11, fontStyle: 'italic' }}
          />
        )}
        <Line
          type="monotone"
          dataKey="v"
          name={name}
          stroke="url(#brass-line)"
          strokeWidth={2.5}
          dot={data.length <= 40 ? { r: 3, fill: 'var(--brass)', stroke: 'var(--card)', strokeWidth: 2 } : false}
          activeDot={{ r: 5, fill: '#d4af37', stroke: 'var(--leather)', strokeWidth: 2 }}
          isAnimationActive={false}
        />
      </LineChart>
    </ResponsiveContainer>
  )
}

function LogForm({ m }: { m: Metric }) {
  const act = useAct()
  const [value, setValue] = useState('')
  const [at, setAt] = useState('')
  const [note, setNote] = useState('')
  const [more, setMore] = useState(false)
  const [busy, setBusy] = useState(false)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    const v = parseFloat(value)
    if (Number.isNaN(v)) return
    setBusy(true)
    const r = await act(() => api.logEntry(m.id, v, at ? fromLocalInput(at) : undefined, note.trim()), `Logged ${fmtNum(v)} ${m.unit}`.trim())
    setBusy(false)
    if (r) { setValue(''); setAt(''); setNote(''); setMore(false) }
  }
  return (
    <form onSubmit={submit} className="mt-4 rounded-2xl bg-sunk p-3">
      <div className="flex flex-wrap items-center gap-2">
        <label className="sr-only" htmlFor={`v-${m.id}`}>Value</label>
        <div className="relative w-36">
          <input id={`v-${m.id}`} className="input !bg-card !pr-10" type="number" inputMode="decimal" step="any" placeholder="Value" value={value} onChange={(e) => setValue(e.target.value)} />
          {m.unit && <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[13px] text-muted">{m.unit}</span>}
        </div>
        <button className="btn btn-primary" disabled={busy || value === ''}>Log {m.logged_today ? '' : 'today'}</button>
        <button type="button" className="btn btn-ghost btn-sm" aria-expanded={more} onClick={() => setMore(!more)}>
          {more ? 'Less' : 'Date & note'}
        </button>
      </div>
      {more && (
        <div className="mt-2 grid gap-2 sm:grid-cols-2">
          <Field label="When (leave empty for now)">
            <input className="input !bg-card" type="datetime-local" value={at} onChange={(e) => setAt(e.target.value)} />
          </Field>
          <Field label="Note">
            <input className="input !bg-card" value={note} onChange={(e) => setNote(e.target.value)} placeholder="Optional" />
          </Field>
        </div>
      )}
    </form>
  )
}

interface MForm { name: string; unit: string; direction: Direction; target: string; area: string; remind_time: string }

function MetricEditor({ open, metric, onClose }: { open: boolean; metric: Metric | null; onClose: () => void }) {
  const act = useAct()
  const init = (): MForm => ({
    name: metric?.name ?? '',
    unit: metric?.unit ?? '',
    direction: (metric?.direction as Direction) ?? 'down',
    target: metric?.target != null ? String(metric.target) : '',
    area: metric?.area ?? '',
    remind_time: metric?.remind_time ?? '',
  })
  const [f, setF] = useState<MForm>(init)
  const [busy, setBusy] = useState(false)
  const set = <K extends keyof MForm>(k: K, v: MForm[K]) => setF((x) => ({ ...x, [k]: v }))
  useEffect(() => { if (open) setF(init()) // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, metric?.id])
  const isNew = !metric

  const save = async () => {
    if (!f.name.trim()) return
    setBusy(true)
    const o = init()
    const body: MetricInput = {}
    const tgt = f.target.trim() === '' ? undefined : Number(f.target)
    if (isNew || f.name !== o.name) body.name = f.name.trim()
    if (isNew || f.unit !== o.unit) body.unit = f.unit.trim()
    if (isNew || f.direction !== o.direction) body.direction = f.direction
    if (tgt !== undefined && !Number.isNaN(tgt) && (isNew || f.target !== o.target)) body.target = tgt
    if (isNew ? f.area : f.area !== o.area) body.area = f.area
    if (isNew ? f.remind_time : f.remind_time !== o.remind_time) body.remind_time = f.remind_time
    const r = isNew
      ? await act(() => api.createMetric(body), (x) => `Now tracking ${x.name}`)
      : Object.keys(body).length ? await act(() => api.updateMetric(metric.id, body), 'Saved') : true
    setBusy(false)
    if (r) onClose()
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isNew ? 'New metric' : `Edit ${metric.name}`}
      footer={
        <>
          <div className="flex-1" />
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn btn-primary" disabled={busy || !f.name.trim()} onClick={save}>{isNew ? 'Create' : 'Save'}</button>
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
        <div className="grid grid-cols-[1fr_7rem] gap-3">
          <Field label="Name"><input className="input" value={f.name} onChange={(e) => set('name', e.target.value)} placeholder="Weight" /></Field>
          <Field label="Unit"><input className="input" value={f.unit} onChange={(e) => set('unit', e.target.value)} placeholder="lbs" /></Field>
        </div>
        <div>
          <span className="field-label">Which way is better?</span>
          <Segmented<Direction>
            label="Direction"
            value={f.direction}
            onChange={(v) => set('direction', v)}
            options={[{ value: 'down', label: '↓ Lower' }, { value: 'up', label: '↑ Higher' }, { value: 'none', label: 'Neither' }]}
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Target" hint={!isNew && metric.target != null ? 'A target can be changed but not removed.' : undefined}>
            <input className="input" type="number" inputMode="decimal" step="any" value={f.target} onChange={(e) => set('target', e.target.value)} placeholder="Optional" />
          </Field>
          <Field label="Daily nudge" hint="Alfred asks for a reading at this time.">
            <div className="flex gap-1">
              <input className="input" type="time" value={f.remind_time} onChange={(e) => set('remind_time', e.target.value)} />
              {f.remind_time && <button type="button" className="icon-btn shrink-0 self-center" aria-label="Clear nudge" onClick={() => set('remind_time', '')}><Icon name="x" size={16} /></button>}
            </div>
          </Field>
        </div>
        <Field label="Area"><AreaSelect value={f.area} onChange={(v) => set('area', v)} noneLabel={isNew ? 'Health (default)' : 'No area'} /></Field>
        <button type="submit" className="hidden" />
      </form>
    </Modal>
  )
}
