import { useCallback, useEffect, useMemo, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '../api'
import type { Anchor, DaySchedule, Task } from '../types'
import { useAct, useData, useToast, useSir } from '../state'
import { useLoad, useMedia } from '../lib/hooks'
import { Card, ConfirmButton, DayStatusChip, ErrorNote, PageHeader, Skeleton } from '../components/ui'
import { Icon } from '../components/Icon'
import { Timeline, type TimelineOverlay } from '../components/Timeline'
import { BlockEditor } from '../components/BlockEditor'
import { AnchorsManager } from '../components/Anchors'
import { PlanDialog, PlanProgress } from '../components/Planning'
import { TaskEditor } from '../components/TaskEditor'
import { addDays, fmtLong, fmtMonthDay, fmtStamp, parseDate } from '../lib/dates'
import { anchorOff, anchorOnDay, DAY_STATUS, dayItems, fmtDuration, fmtMin, KIND_META, spanLabel, toMin, weekStart, type TBlock } from '../lib/schedule'
import { CheckinFlow } from '../components/Checkin'
import { cx, plural } from '../lib/format'

export default function Schedule() {
  const sir = useSir()
  const { today, version, areas, planJob } = useData()
  const toast = useToast()
  const wide = useMedia('(min-width: 1024px)')
  const [selected, setSelected] = useState(today)
  const ws = weekStart(selected)
  const { data, setData, error, loading, reload } = useLoad(() => api.schedule(ws, 7), [ws, version])
  const { data: anchors } = useLoad(() => api.anchors(), [version])
  const { data: status } = useLoad(() => api.status(), [])
  const base = useMemo<[number, number] | undefined>(
    () => (status?.planner ? [Math.floor(toMin(status.planner.day_start) / 60) * 60, Math.ceil(toMin(status.planner.day_end) / 60) * 60] : undefined),
    [status],
  )
  const [checkinOpen, setCheckinOpen] = useState(false)

  // Another member's calendar, shown read-only beside mine (if they share it with me).
  const { data: hh } = useLoad(() => api.household(), [])
  const sharedCals = hh?.calendars_shared_with_me ?? []
  const [params, setParams] = useSearchParams()
  const [overlayId, setOverlayId] = useState<number | null>(() => Number(params.get('of')) || readOverlay())
  const overlayMember = sharedCals.find((m) => m.id === overlayId) ?? null
  const showOverlay = (id: number | null) => {
    setOverlayId(id)
    writeOverlay(id)
    if (params.has('of')) { params.delete('of'); setParams(params, { replace: true }) }
  }
  useEffect(() => { if (params.get('of')) writeOverlay(Number(params.get('of'))) }, []) // eslint-disable-line react-hooks/exhaustive-deps
  const theirs = useLoad(
    () => (overlayMember ? api.schedule(ws, 7, overlayMember.id) : Promise.resolve(null)),
    [ws, overlayMember?.id, version],
  )
  const overlay = useMemo<TimelineOverlay | undefined>(
    () => (overlayMember && theirs.data ? { label: overlayMember.name, byDate: Object.fromEntries(theirs.data.map((d) => [d.date, d.blocks])) } : undefined),
    [overlayMember, theirs.data],
  )

  const [editBlock, setEditBlock] = useState<TBlock | null>(null)
  const [newBlock, setNewBlock] = useState<{ date: string; start: string; end: string } | null>(null)
  const [anchorsOpen, setAnchorsOpen] = useState<{ editId: number | null } | null>(null)
  const [planOpen, setPlanOpen] = useState<{ start: string; days: number } | null>(null)
  const [task, setTask] = useState<Task | null>(null)

  const days = useMemo(() => (data ?? []).map((d) => ({ day: d, items: dayItems(d, anchors ?? [], areas) })), [data, anchors, areas])
  const sel = days.find((d) => d.day.date === selected)

  const onBlock = useCallback((b: TBlock) => {
    if (b.virtual) setAnchorsOpen({ editId: b.anchor_id })
    else setEditBlock(b)
  }, [])
  const onEmpty = useCallback((date: string, m: number) => setNewBlock({ date, start: fmtMin(m), end: fmtMin(Math.min(m + 60, 1440)) }), [])
  const onMove = useCallback(async (b: TBlock, date: string, start: string, end: string) => {
    // Optimistic: move it locally first.
    setData((ds) => ds?.map((d) => ({
      ...d,
      blocks: d.date === date
        ? [...d.blocks.filter((x) => x.id !== b.id), { ...b, date, start, end }]
        : d.blocks.filter((x) => x.id !== b.id),
      status: d.date === date || d.date === b.date ? 'edited' : d.status,
    })) ?? null)
    try {
      await api.updateBlock(b.id, { start, end, ...(date !== b.date ? { date } : {}) })
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
    }
    void reload()
  }, [setData, reload, toast])

  const openTask = async (id: number) => {
    const all = [...(await api.tasks('open').catch(() => [])), ...(await api.tasks('done').catch(() => []))]
    const t = all.find((x) => x.id === id)
    if (!t) return toast('That task no longer exists.', 'bad')
    setEditBlock(null)
    setTask(t)
  }

  const weekLabel = `${fmtMonthDay(ws)} – ${fmtMonthDay(addDays(ws, 6))}`
  const thisWeek = weekStart(today) === ws
  const nextMon = addDays(weekStart(today), 7)

  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="Time-blocked"
        title="Schedule"
        subtitle={`Your days, laid out hour by hour. Adjust as you see fit, ${sir} — I shall handle the rest.`}
        action={
          <>
            <button className="btn" onClick={() => setAnchorsOpen({ editId: null })}><Icon name="flag" size={17} />Fixed commitments</button>
            <button className="btn btn-violet" disabled={!!planJob} onClick={() => setPlanOpen(thisWeek ? { start: today, days: 7 - ((parseDate(today).getDay() + 6) % 7) } : { start: ws < today ? today : ws, days: 7 })}>
              <Icon name="sparkle" size={17} />{thisWeek ? 'Plan this week' : ws > today ? 'Plan this week' : 'Plan…'}
            </button>
          </>
        }
      />
      <PlanProgress className="mb-4" />

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <div className="seg">
          <button aria-label="Previous week" onClick={() => setSelected(addDays(selected, -7))}><Icon name="chevron" size={16} className="rotate-180" /></button>
          <button aria-pressed={thisWeek} onClick={() => setSelected(today)}>This week</button>
          <button aria-label="Next week" onClick={() => setSelected(addDays(selected, 7))}><Icon name="chevron" size={16} /></button>
        </div>
        <span className="font-serif text-[17px] text-ink">{weekLabel}</span>
        <div className="flex-1" />
        {sharedCals.map((m) => (
          <button key={m.id} className="chip" aria-pressed={overlayMember?.id === m.id} onClick={() => showOverlay(overlayMember?.id === m.id ? null : m.id)}
            title={overlayMember?.id === m.id ? `Hide ${m.name}’s calendar` : `Show ${m.name}’s calendar beside yours`}>
            <Icon name="eye" size={15} />{m.name}’s calendar
          </button>
        ))}
        {thisWeek && (
          <button className="btn btn-sm btn-ghost" disabled={!!planJob} onClick={() => setPlanOpen({ start: nextMon, days: 7 })}>Plan next week →</button>
        )}
      </div>

      {/* Mobile day strip */}
      {!wide && data && (
        <div className="-mx-4 mb-4 grid grid-cols-7 gap-1 px-4" role="tablist" aria-label="Day">
          {data.map((d) => <DayTab key={d.date} d={d} today={today} selected={selected === d.date} onClick={() => setSelected(d.date)} />)}
        </div>
      )}

      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <Skeleton className="h-[600px]" />}

      {sel && (
        <DayPanel
          day={sel.day}
          today={today}
          anchors={anchors ?? []}
          onPlan={() => setPlanOpen({ start: sel.day.date, days: 1 })}
          onAdd={() => onEmpty(sel.day.date, sel.day.date === today ? Math.ceil((new Date().getHours() * 60 + new Date().getMinutes()) / 15) * 15 : 540)}
          onOpenTask={(t) => setTask(t)}
          onCheckin={() => setCheckinOpen(true)}
        />
      )}

      {data && (
        <Card className="mt-4 overflow-visible px-2 pb-3 pt-2 md:px-3">
          {overlayMember && (
            <div className="mx-1 mb-2 mt-1 flex flex-wrap items-center gap-2 rounded-xl border border-violet/25 bg-violet-soft px-3 py-2 text-[13px] text-ink-2">
              <Icon name="eye" size={15} className="shrink-0 text-violet" />
              <span className="min-w-0 flex-1">
                {theirs.error
                  ? <>I couldn’t fetch {overlayMember.name}’s calendar: {theirs.error}</>
                  : <>{overlayMember.name}’s calendar is shown in the shaded strip of each day, for reference only.</>}
              </span>
              <button className="btn btn-sm btn-ghost" onClick={() => showOverlay(null)}>Hide</button>
            </div>
          )}
          {wide ? (
            <Timeline
              days={days.map((d) => ({ date: d.day.date, items: d.items }))}
              today={today}
              hourPx={46}
              base={base}
              selected={selected}
              onBlock={onBlock}
              onEmpty={onEmpty}
              onMove={onMove}
              overlay={overlay}
              header={(date, i) => <ColHeader d={days[i].day} off={(anchors ?? []).filter((a) => anchorOnDay(a, date) && anchorOff(a, date))} today={today} selected={selected === date} onClick={() => setSelected(date)} />}
            />
          ) : sel ? (
            <Timeline days={[{ date: sel.day.date, items: sel.items }]} today={today} hourPx={60} base={base} onBlock={onBlock} onEmpty={onEmpty} overlay={overlay} />
          ) : null}
          <Legend overlay={overlayMember?.name} />
        </Card>
      )}

      <BlockEditor
        open={!!editBlock || !!newBlock}
        block={editBlock}
        defaults={newBlock ?? undefined}
        onClose={() => { setEditBlock(null); setNewBlock(null) }}
        onOpenTask={openTask}
        onEditAnchor={(id) => { setEditBlock(null); setAnchorsOpen({ editId: id }) }}
      />
      <AnchorsManager open={!!anchorsOpen} editId={anchorsOpen?.editId} anchors={anchors ?? []} onClose={() => setAnchorsOpen(null)} />
      <PlanDialog open={!!planOpen} initialStart={planOpen?.start} initialDays={planOpen?.days} onClose={() => setPlanOpen(null)} />
      <TaskEditor open={!!task} task={task} onClose={() => setTask(null)} />
      <CheckinFlow open={checkinOpen} onClose={() => setCheckinOpen(false)} />
    </div>
  )
}

function ColHeader({ d, off, today, selected, onClick }: { d: DaySchedule; off: Anchor[]; today: string; selected: boolean; onClick: () => void }) {
  const isToday = d.date === today
  return (
    <button
      onClick={onClick}
      aria-pressed={selected}
      className={cx('mb-1 flex w-full flex-col items-center rounded-xl px-1 py-1.5 transition-colors', selected ? 'bg-card shadow-soft' : 'hover:bg-card/60')}
    >
      <span className="label !text-[10px]">{d.weekday.slice(0, 3)}</span>
      <span className={cx('mt-0.5 flex h-8 w-8 items-center justify-center rounded-full font-serif text-[18px]', isToday ? 'bg-accent text-accent-ink' : 'text-ink')}>
        {parseDate(d.date).getDate()}
      </span>
      <span className="mt-1 flex items-center gap-1">
        <DayStatusChip status={d.status} small />
      </span>
      <span className="mt-0.5 text-[10.5px] text-muted">
        {d.planned_minutes ? fmtDuration(d.planned_minutes) : '—'}{d.unplaced.length > 0 && <span className="ml-1 text-bad" title={`${d.unplaced.length} unplaced`}>⚠ {d.unplaced.length}</span>}
      </span>
      {off.map((a) => (
        <span key={a.id} className="mt-0.5 max-w-full truncate rounded-full bg-sunk px-1.5 text-[10px] text-muted" title={`${a.title} is off this day`}>
          <s>{a.title}</s> · off
        </span>
      ))}
    </button>
  )
}

function DayTab({ d, today, selected, onClick }: { d: DaySchedule; today: string; selected: boolean; onClick: () => void }) {
  const dot = d.status === 'approved' ? 'bg-good' : d.status === 'edited' ? 'bg-accent' : d.status === 'draft' ? 'bg-violet' : 'bg-line-2'
  return (
    <button
      role="tab"
      aria-selected={selected}
      onClick={onClick}
      className={cx('flex flex-col items-center rounded-2xl py-2 transition-colors', selected ? 'bg-ink text-paper' : 'bg-card text-ink shadow-soft')}
    >
      <span className={cx('text-[10.5px] font-semibold uppercase', selected ? 'text-paper/70' : 'text-muted')}>{d.weekday.slice(0, 2)}</span>
      <span className={cx('font-serif text-[18px] leading-tight', d.date === today && !selected && 'text-accent')}>{parseDate(d.date).getDate()}</span>
      <span className={cx('mt-0.5 h-1.5 w-1.5 rounded-full', dot)} aria-label={DAY_STATUS[d.status]?.label} />
    </button>
  )
}

function DayPanel({ day, today, anchors, onPlan, onAdd, onOpenTask, onCheckin }: { day: DaySchedule; today: string; anchors: Anchor[]; onPlan: () => void; onAdd: () => void; onOpenTask: (t: Task) => void; onCheckin: () => void }) {
  const sir = useSir()
  const act = useAct()
  const { plan, planJob } = useData()
  const [instr, setInstr] = useState('')
  const [showInstr, setShowInstr] = useState(false)
  const [changedOn, setChangedOn] = useState<string | null>(null)
  const commitments = anchors.filter((a) => anchorOnDay(a, day.date)).sort((a, b) => a.start.localeCompare(b.start))
  const toggleOff = async (a: Anchor) => {
    const off = anchorOff(a, day.date)
    const ok = await act(
      () => (off ? api.unskipAnchor(a.id, day.date) : api.skipAnchor(a.id, day.date)),
      off ? `“${a.title}” is back on, ${sir}.` : `Very good — no “${a.title}” that day.`,
    )
    if (ok) setChangedOn(day.date)
  }
  const past = day.date < today
  const planned = day.status !== 'none'
  const canApprove = (day.status === 'draft' || day.status === 'edited') && day.blocks.length > 0 && !past

  const replan = () => {
    void plan({ start_date: day.date, days: 1, instructions: instr.trim() || undefined, force: true })
    setShowInstr(false)
    setInstr('')
  }

  return (
    <Card className="p-4 md:p-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-[21px] leading-tight text-ink">{day.date === today ? 'Today' : fmtLong(day.date)}</h2>
            <DayStatusChip status={day.status} />
          </div>
          <p className="mt-0.5 text-[13px] text-muted">
            {day.date === today && `${fmtLong(day.date)} · `}
            {day.planned_minutes ? `${fmtDuration(day.planned_minutes)} planned` : 'Nothing planned'}
            {day.generated_at && planned && ` · drafted ${fmtStamp(day.generated_at, today).toLowerCase()}`}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {day.date === today && (
            <button className="btn btn-sm" onClick={onCheckin}><Icon name="moon" size={15} className="text-violet" />Review my day</button>
          )}
          <button className="btn btn-sm" onClick={onAdd}><Icon name="plus" size={15} />Block</button>
          {!past && (
            <button className="btn btn-sm" disabled={!!planJob} onClick={() => (planned ? setShowInstr(!showInstr) : onPlan())} aria-expanded={planned ? showInstr : undefined}>
              <Icon name="sparkle" size={15} className="text-violet" />{planned ? 'Re-plan' : 'Plan this day'}
            </button>
          )}
          {!past && day.status !== 'none' && (
            <ConfirmButton
              className="btn btn-sm btn-ghost btn-danger"
              label="Clear this day's plan"
              confirmText="Clear the plan?"
              onConfirm={() => act(() => api.resetDay(day.date), `Cleared ${day.date === today ? 'today' : day.weekday}`)}
            >
              Clear
            </ConfirmButton>
          )}
          {canApprove && (
            <button className="btn btn-sm btn-primary" onClick={() => act(() => api.approveDay(day.date), `✓ ${day.weekday} approved`)}>
              <Icon name="check" size={15} />Approve
            </button>
          )}
        </div>
      </div>

      {commitments.length > 0 && (
        <div className="mt-3">
          <div className="label mb-1.5">Fixed commitments this day</div>
          <ul className="flex flex-wrap gap-1.5">
            {commitments.map((a) => {
              const off = anchorOff(a, day.date)
              return (
                <li key={a.id}>
                  <button
                    className="chip"
                    aria-pressed={!off}
                    disabled={past}
                    onClick={() => toggleOff(a)}
                    title={off ? 'Off this day — tap to put it back' : 'Tap if it’s off this day'}
                  >
                    {a.area_icon && <span aria-hidden="true">{a.area_icon}</span>}
                    <span className={cx(off && 'line-through')}>{a.title}</span>
                    <span className="text-[11.5px] opacity-75">{off ? 'off this day' : spanLabel(a.start, a.end)}</span>
                  </button>
                </li>
              )
            })}
          </ul>
          {changedOn === day.date && !past && (
            <div className="animate-fade-up mt-2.5 flex flex-wrap items-center gap-2 rounded-xl border border-line bg-sunk px-3 py-2">
              <span className="flex-1 text-[13px] text-ink-2">The day has changed shape, {sir}. Shall I re-plan it?</span>
              <button className="btn btn-sm btn-primary" disabled={!!planJob} onClick={() => { setChangedOn(null); onPlan() }}>Re-plan this day</button>
              <button className="btn btn-sm btn-ghost" onClick={() => setChangedOn(null)}>Not now</button>
            </div>
          )}
        </div>
      )}

      {day.summary && <p className="mt-3 font-serif text-[15.5px] italic leading-snug text-ink-2">“{day.summary}”</p>}

      {showInstr && (
        <div className="animate-fade-up mt-3 rounded-2xl bg-violet-soft p-3">
          <label className="field-label" htmlFor="replan-instr">Any instructions for this re-plan? (optional)</label>
          <div className="flex flex-wrap gap-2">
            <input id="replan-instr" className="input min-w-[200px] flex-1 !bg-card" value={instr} onChange={(e) => setInstr(e.target.value)}
              placeholder="Keep it light · Move focus time to the afternoon" onKeyDown={(e) => e.key === 'Enter' && replan()} />
            <button className="btn btn-violet" onClick={replan} disabled={!!planJob}>Re-plan {day.date === today ? 'rest of today' : day.weekday}</button>
          </div>
          <p className="mt-1.5 text-[12px] text-muted">
            Replaces planned blocks{day.status === 'edited' || day.status === 'approved' ? ', including your edits' : ''}. Done and skipped blocks stay. About a minute.
          </p>
        </div>
      )}

      {day.unplaced.length > 0 && (
        <div className="mt-3 rounded-2xl border border-accent/25 bg-accent-soft px-3 py-2.5">
          <div className="text-[13px] font-semibold text-accent">⚠ Didn’t fit — {plural(day.unplaced.length, 'task')}</div>
          <ul className="mt-1 flex flex-wrap gap-1.5">
            {day.unplaced.map((t) => (
              <li key={t.id}>
                <button className="chip !min-h-[28px] !bg-card text-[12.5px]" onClick={() => onOpenTask(t)}>
                  {t.area_icon} {t.title}{t.estimate_min ? ` · ${t.estimate_min}m` : ''}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Card>
  )
}

const OVERLAY_KEY = 'alfred.schedule.overlay'
function readOverlay(): number | null {
  try { return Number(localStorage.getItem(OVERLAY_KEY)) || null } catch { return null }
}
function writeOverlay(id: number | null) {
  try { if (id) localStorage.setItem(OVERLAY_KEY, String(id)); else localStorage.removeItem(OVERLAY_KEY) } catch { /* private mode */ }
}

function Legend({ overlay }: { overlay?: string }) {
  return (
    <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 px-2 text-[11.5px] text-muted">
      {(['task', 'habit', 'focus', 'admin', 'meal', 'break'] as const).map((k) => (
        <span key={k} className="inline-flex items-center gap-1"><span className="h-2 w-2 rounded-full" style={{ background: KIND_META[k].color }} />{KIND_META[k].label}</span>
      ))}
      <span className="inline-flex items-center gap-1"><span className="h-2.5 w-3 rounded-sm" style={{ background: 'repeating-linear-gradient(135deg, var(--sunk) 0 3px, var(--line-2) 3px 4px)' }} />Fixed</span>
      {overlay && <span className="inline-flex items-center gap-1"><span className="h-2.5 w-3 rounded-sm border-l-2 border-violet/50 bg-violet-soft" />{overlay}’s (read-only)</span>}
      <span className="hidden md:inline">· Click empty time to add a block · drag to move, drag the bottom edge to resize</span>
      <span className="md:hidden">· Tap empty time to add a block</span>
    </div>
  )
}
