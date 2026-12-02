import { useMemo, useState } from 'react'
import { cloth } from '../lib/schedule'
import { Link, useLocation, useNavigate } from 'react-router-dom'
import { api } from '../api'
import type { AgentAction, Metric, Suggestion, Task } from '../types'
import { useAct, useData, useToast, useSir } from '../state'
import { useComplete } from '../components/useComplete'
import { TaskRow } from '../components/TaskRow'
import { TaskEditor } from '../components/TaskEditor'
import { Card, CheckCircle, Empty, ErrorNote, ProgressBar, SectionHeader, Skeleton, Thinking } from '../components/ui'
import { Icon } from '../components/Icon'
import { Sparkline } from '../components/Sparkline'
import { Heatmap } from '../components/Heatmap'
import { TodaySchedule } from '../components/TodaySchedule'
import { CheckinCard, CheckinFlow } from '../components/Checkin'
import { ActionChips, RichText } from '../components/ActionChips'
import { useElapsed, useLoad } from '../lib/hooks'
import { cx, fmtDelta, fmtNum, plural, trendTone } from '../lib/format'
import { addDays, fmtLong, fmtStamp, greeting, relDay } from '../lib/dates'
import { effectiveWeight } from '../lib/weight'
import { ImportanceBar } from '../components/Importance'
import { suggestionWhen } from '../lib/household'

export default function Today() {
  const sir = useSir()
  const { dash, dashError, refresh, today, version } = useData()
  const { data: openTasks } = useLoad(() => api.tasks('open'), [version])
  const [editing, setEditing] = useState<Task | null>(null)
  const { completing, complete } = useComplete()
  const loc = useLocation()
  const navigate = useNavigate()
  const [checkinOpen, setCheckinOpen] = useState(loc.pathname === '/checkin')

  if (!dash) {
    return dashError ? <ErrorNote onRetry={refresh}>{dashError}</ErrorNote> : <TodaySkeleton />
  }
  const { agenda, habits, goals, metrics, lists, completions, wins } = dash
  const bestStreak = habits.reduce((m, h) => Math.max(m, h.streak ?? 0), 0)
  const habitIds = new Set(habits.map((h) => h.id))
  const todos = (openTasks ?? []).filter((t) => t.kind === 'todo')
  // To-dos planned for (or due by) today sit alongside the day's tasks.
  const todosToday = todos
    .filter((t) => (t.do_date && t.do_date <= today) || (t.due_date && t.due_date <= today))
    .sort((a, b) => effectiveWeight(b) - effectiveWeight(a))
  const todoToday = new Set(todosToday.map((t) => t.id))
  const notTodo = (t: Task) => t.kind !== 'todo' && !habitIds.has(t.id)
  const overdue = agenda.overdue.filter(notTodo)
  const tasksToday = [...agenda.today.filter(notTodo), ...todosToday]
  const upcoming = agenda.upcoming.filter((t) => !habitIds.has(t.id) && !todoToday.has(t.id))
  const backlog = todos.filter((t) => !t.do_date && !todoToday.has(t.id)).sort((a, b) => effectiveWeight(b) - effectiveWeight(a))
  const allClear = overdue.length === 0 && tasksToday.length === 0

  return (
    <div className="animate-fade-up">
      <header className="mb-6 pt-2 md:pt-4">
        <div className="label mb-1">{fmtLong(today)}</div>
        <h1 className="text-[32px] leading-[1.08] text-ink md:text-[40px]">
          {greeting(dash.now)}, <span className="italic text-accent">{sir}</span>.
        </h1>
        <p className="mt-2 font-serif text-[18px] italic text-muted">{summaryLine(tasksToday.length, overdue.length, agenda.done_today.length, sir)}</p>
        <hr className="brass-rule mt-3 w-48 !bg-[linear-gradient(90deg,#b08d57,#d4af37_40%,transparent)]" />
      </header>

      <div className="mb-6 grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Stat label="On today" value={tasksToday.length} icon="sun" />
        <Stat label="Overdue" value={overdue.length} icon="flag" tone={overdue.length ? 'bad' : undefined} />
        <Stat label="Done today" value={agenda.done_today.length} icon="check" tone={agenda.done_today.length ? 'good' : undefined} />
        <Stat label="Best streak" value={bestStreak} icon="sparkle" suffix={bestStreak ? '🔥' : ''} />
      </div>

      <Suggestions />
      <div className="mb-5 empty:hidden"><CheckinCard onOpen={() => setCheckinOpen(true)} /></div>
      {dash.schedule && <div className="mb-5"><TodaySchedule day={dash.schedule} /></div>}

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-[minmax(0,1.35fr)_minmax(0,1fr)] [&>*]:min-w-0">
        {/* ---------------- left column */}
        <div className="space-y-5">
          <Card className="p-5">
            <QuickAdd />
            {overdue.length > 0 && (
              <div className="mt-5">
                <div className="label mb-1 !text-bad">Overdue · {overdue.length}</div>
                <ul className="divide-y divide-line">
                  {overdue.map((t) => (
                    <TaskRow key={t.id} task={t} today={today} checked={completing.has(t.id)} onToggle={() => complete(t)} onOpen={() => setEditing(t)} />
                  ))}
                </ul>
              </div>
            )}
            <div className="mt-5">
              <div className="label mb-1">Today{tasksToday.length ? ` · ${tasksToday.length}` : ''}</div>
              {tasksToday.length ? (
                <ul className="divide-y divide-line">
                  {tasksToday.map((t) => (
                    <TaskRow key={t.id} task={t} today={today} showDate={false} checked={completing.has(t.id)} onToggle={() => complete(t)} onOpen={() => setEditing(t)} />
                  ))}
                </ul>
              ) : (
                <Empty icon={allClear ? '☀️' : '👌'} title={allClear ? 'A clear day' : 'Today’s list is done'} className="!py-5">
                  {agenda.done_today.length
                    ? `You’ve already seen to ${plural(agenda.done_today.length, 'thing')} today. Very good, ${sir}.`
                    : `Nothing due today, ${sir}. Add something above, or enjoy the quiet.`}
                </Empty>
              )}
            </div>
            {agenda.done_today.length > 0 && (
              <details className="mt-3 group">
                <summary className="cursor-pointer list-none text-[13px] font-medium text-muted hover:text-ink">
                  <span className="inline-flex items-center gap-1"><Icon name="chevron" size={14} className="transition-transform group-open:rotate-90" />
                    Done today · {agenda.done_today.length}</span>
                </summary>
                <ul className="mt-2 space-y-1.5 pl-5">
                  {agenda.done_today.map((d, i) => (
                    <li key={i} className="flex items-center gap-2 text-[14px] text-muted">
                      <Icon name="check" size={14} className="text-good" />
                      <span className="line-through decoration-muted/50">{d.title}</span>
                      <span className="ml-auto text-[12px]">{d.done_at.slice(11, 16)}</span>
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </Card>

          <BacklogTeaser items={backlog} today={today} onOpen={setEditing} />

          {habits.length > 0 && <Habits habits={habits} today={today} doneIds={new Set(agenda.done_today.map((d) => d.task_id))} onToggle={complete} completing={completing} />}

          <Card className="p-5">
            <SectionHeader label="Coming up" title="Next 7 days" action={<Link to="/tasks?view=task" className="text-[13px] font-medium text-accent hover:underline">All tasks →</Link>} />
            {upcoming.length ? (
              <ul className="divide-y divide-line">
                {upcoming.slice(0, 10).map((t) => (
                  <TaskRow key={t.id} task={t} today={today} compact checked={completing.has(t.id)} onToggle={() => complete(t)} onOpen={() => setEditing(t)} />
                ))}
              </ul>
            ) : (
              <Empty icon="🗓️" title="Nothing scheduled" className="!py-4">The week ahead is open.</Empty>
            )}
          </Card>
        </div>

        {/* ---------------- right column */}
        <div className="space-y-5">
          <section>
            <SectionHeader label="Tracking" title="Your numbers" action={<Link to="/tracking" className="text-[13px] font-medium text-accent hover:underline">Details →</Link>} />
            {metrics.length ? (
              <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-1">
                {metrics.map((m) => <MetricMini key={m.id} m={m} />)}
              </div>
            ) : (
              <Card className="p-2"><Empty icon="📈" title="Nothing tracked yet">Tell Alfred “Weighed 212 this morning” and he’ll start a chart.</Empty></Card>
            )}
          </section>

          <Card className="p-5">
            <SectionHeader label="Goals" title="What you’re working toward" action={<Link to="/goals" className="text-[13px] font-medium text-accent hover:underline">All →</Link>} />
            {goals.length ? (
              <ul className="space-y-4">
                {goals.map((g) => (
                  <li key={g.id}>
                    <div className="mb-1.5 flex items-baseline justify-between gap-3">
                      <span className="min-w-0 truncate text-[15px] font-medium text-ink">{g.area_icon} {g.title}</span>
                      <span className="shrink-0 text-[13px] font-semibold text-ink-2">{g.pct ?? 0}%</span>
                    </div>
                    <ProgressBar pct={g.pct ?? 0} color={g.area_color ? cloth(g.area_color) : undefined} label={g.title} />
                    <div className="mt-1 flex justify-between text-[12px] text-muted">
                      <span>{g.metric && g.current != null ? `${fmtNum(g.current)} → ${fmtNum(g.target_value)} ${g.metric_unit ?? ''}` : g.task_total ? `${g.task_done}/${g.task_total} tasks` : ''}</span>
                      {g.days_left != null && <span>{g.days_left >= 0 ? `${g.days_left} days left` : 'Past target date'}</span>}
                    </div>
                  </li>
                ))}
              </ul>
            ) : (
              <Empty icon="🎯" title="No active goals" className="!py-4"><Link className="text-accent underline" to="/goals">Set one</Link> — something you’d be proud of in 3 months.</Empty>
            )}
          </Card>

          <Card className="p-5">
            <SectionHeader label="Momentum" title="Last 28 days" />
            <Heatmap days={completions} />
          </Card>

          {lists.length > 0 && (
            <Card className="p-5">
              <SectionHeader label="Lists" title="On your lists" action={<Link to="/lists" className="text-[13px] font-medium text-accent hover:underline">Open →</Link>} />
              <ul className="space-y-2.5">
                {lists.map((l) => (
                  <li key={l.id}>
                    <Link to="/lists" className="flex items-baseline justify-between gap-3 rounded-lg hover:text-accent">
                      <span className="font-medium text-ink">{l.area_icon ?? '📝'} {l.name}</span>
                      <span className="text-[13px] text-muted">{l.open ? `${l.open} open` : 'all done'}</span>
                    </Link>
                    {l.open > 0 && (
                      <p className="mt-0.5 truncate text-[13px] text-muted">
                        {l.items.filter((i) => !i.checked).slice(0, 6).map((i) => i.text).join(' · ')}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            </Card>
          )}

          <Card className="p-5">
            <SectionHeader label="Wins" title="Recent wins" action={<Link to="/journal" className="text-[13px] font-medium text-accent hover:underline">Journal →</Link>} />
            {wins.length ? (
              <ul className="space-y-3">
                {wins.map((w) => (
                  <li key={w.id} className="flex gap-3">
                    <span aria-hidden="true" className="text-lg leading-6">🏆</span>
                    <div className="min-w-0">
                      <p className="text-[14.5px] leading-snug text-ink">{w.text}</p>
                      <p className="text-[12px] text-muted">{relDay(w.created_at.slice(0, 10), today)}</p>
                    </div>
                  </li>
                ))}
              </ul>
            ) : (
              <Empty icon="🏆" title="Wins go here" className="!py-4">Small ones count. Log them in the Journal or tell Alfred.</Empty>
            )}
          </Card>
        </div>
      </div>

      <TaskEditor open={!!editing} task={editing} onClose={() => setEditing(null)} />
      <CheckinFlow open={checkinOpen} onClose={() => { setCheckinOpen(false); if (loc.pathname === '/checkin') navigate('/', { replace: true }) }} />
    </div>
  )
}

function BacklogTeaser({ items, today, onOpen }: { items: Task[]; today: string; onOpen: (t: Task) => void }) {
  const sir = useSir()
  if (!items.length) return null
  const mins = items.reduce((n, t) => n + (t.estimate_min ?? 0), 0)
  return (
    <Card className="p-5">
      <SectionHeader
        label="Backlog"
        title="When you have a moment"
        action={<Link to="/tasks?view=todo" className="text-[13px] font-medium text-accent hover:underline">All {items.length} →</Link>}
      />
      <ul className="divide-y divide-line">
        {items.slice(0, 3).map((t) => (
          <li key={t.id}>
            <button className="flex w-full items-center gap-3 py-2.5 text-left" onClick={() => onOpen(t)}>
              <ImportanceBar weight={t.weight} />
              <span className="min-w-0 flex-1 truncate text-[15px] text-ink">{t.title}</span>
              <span className="shrink-0 text-[12px] text-muted">
                {t.due_date ? `by ${relDay(t.due_date, today).replace('Today', 'today').replace('Tomorrow', 'tomorrow')}` : ''}
                {t.due_date && t.estimate_min ? ' · ' : ''}
                {t.estimate_min ? `${t.estimate_min}m` : ''}
              </span>
            </button>
          </li>
        ))}
      </ul>
      <p className="mt-2 text-[12.5px] italic text-muted">
        {items.length > 3 ? `and ${items.length - 3} more on the list` : 'That is the whole list'}{mins ? ` · about ${mins >= 60 ? `${Math.round(mins / 6) / 10} hours` : `${mins} minutes`} all told` : ''}. I’ll slot them into free time, {sir}.
      </p>
    </Card>
  )
}

function summaryLine(today: number, overdue: number, done: number, sir: string) {
  if (!today && !overdue) return done ? `All in order — ${plural(done, 'thing')} seen to today.` : `Nothing pressing today, ${sir}. A fine day to get ahead.`
  const parts = []
  if (today) parts.push(`${plural(today, 'matter')} on today’s list`)
  if (overdue) parts.push(`${overdue} carried over`)
  return parts.join(', ') + (done ? ` · ${done} done already. Splendid.` : `. One at a time, ${sir}.`)
}

function Stat({ label, value, icon, tone, suffix }: { label: string; value: number; icon: string; tone?: 'good' | 'bad'; suffix?: string }) {
  return (
    <div className="card px-4 py-3.5">
      <div className="flex items-center justify-between">
        <span className="label">{label}</span>
        <Icon name={icon} size={16} className={tone === 'bad' ? 'text-bad' : tone === 'good' ? 'text-good' : 'text-muted'} />
      </div>
      <div className={cx('mt-1 font-serif text-[30px] leading-none', tone === 'bad' ? 'text-bad' : 'text-ink')}>
        {value}{suffix && <span className="ml-1 text-[20px]">{suffix}</span>}
      </div>
    </div>
  )
}

function QuickAdd() {
  const sir = useSir()
  const { today, chat } = useData()
  const act = useAct()
  const toast = useToast()
  const [text, setText] = useState('')
  const [mode, setMode] = useState<'task' | 'alfred'>('task')
  const [reply, setReply] = useState<{ reply: string; actions: AgentAction[] } | null>(null)
  const [busy, setBusy] = useState(false)
  const elapsed = useElapsed(busy && mode === 'alfred')

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    const t = text.trim()
    if (!t || busy) return
    setBusy(true)
    if (mode === 'task') {
      const r = await act(() => api.createTask({ title: t, due_date: today }), (x) => `Added “${x.title}” for today`)
      if (r) setText('')
    } else {
      setReply(null)
      const r = await chat.send(t)
      if (r) {
        setReply(r)
        setText('')
      } else toast(`My apologies, ${sir} — I couldn’t answer just now.`, 'bad')
    }
    setBusy(false)
  }

  return (
    <div>
      <form onSubmit={submit} className="flex items-center gap-2">
        <label className="sr-only" htmlFor="quick-add">{mode === 'task' ? 'Add a task for today' : 'Tell Alfred'}</label>
        <div className={cx('flex flex-1 items-center gap-2 rounded-2xl border bg-sunk px-3 transition-colors focus-within:bg-card',
          mode === 'alfred' ? 'border-violet/40 focus-within:border-violet' : 'border-line focus-within:border-accent')}>
          <Icon name={mode === 'task' ? 'plus' : 'sparkle'} size={18} className={mode === 'task' ? 'text-accent' : 'text-violet'} />
          <input
            id="quick-add"
            className="min-h-[46px] w-full bg-transparent text-[16px] text-ink outline-none placeholder:text-muted"
            placeholder={mode === 'task' ? 'Add a task for today…' : `Tell Alfred anything, ${sir} — “dentist next Tue at 3”`}
            value={text}
            onChange={(e) => setText(e.target.value)}
            disabled={busy && mode === 'alfred'}
            enterKeyHint="send"
          />
        </div>
        <button className={cx('btn', mode === 'task' ? 'btn-primary' : 'btn-violet')} disabled={!text.trim() || busy} aria-label="Add">
          {busy && mode === 'alfred' ? '…' : <Icon name={mode === 'task' ? 'plus' : 'send'} size={18} />}
        </button>
      </form>
      <div className="mt-2 flex items-center justify-between gap-2">
        <button
          type="button"
          role="switch"
          aria-checked={mode === 'alfred'}
          onClick={() => setMode(mode === 'task' ? 'alfred' : 'task')}
          className="inline-flex items-center gap-2 rounded-full px-1 py-0.5 text-[12.5px] font-medium text-muted hover:text-ink"
        >
          <span className={cx('relative h-[18px] w-8 rounded-full transition-colors', mode === 'alfred' ? 'bg-violet' : 'bg-line-2')}>
            <span className={cx('absolute top-[2px] h-[14px] w-[14px] rounded-full bg-white shadow transition-all', mode === 'alfred' ? 'left-[16px]' : 'left-[2px]')} />
          </span>
          Ask Alfred instead (natural language)
        </button>
      </div>
      {busy && mode === 'alfred' && (
        <div className="mt-3 rounded-2xl bg-violet-soft px-4 py-3 text-[14px]">
          <Thinking label={elapsed > 12 ? `Alfred is thinking… ${elapsed}s (the local model can take a minute)` : 'Alfred is thinking…'} />
        </div>
      )}
      {reply && !busy && (
        <div className="animate-fade-up mt-3 rounded-2xl bg-violet-soft px-4 py-3 text-[14.5px] text-ink">
          <div className="flex items-start justify-between gap-2">
            <RichText text={reply.reply} />
            <button className="icon-btn -mr-2 -mt-1 shrink-0" aria-label="Dismiss" onClick={() => setReply(null)}><Icon name="x" size={16} /></button>
          </div>
          <ActionChips actions={reply.actions} />
        </div>
      )}
    </div>
  )
}

function Habits({ habits, today, doneIds, onToggle, completing }: { habits: Task[]; today: string; doneIds: Set<number>; onToggle: (t: Task) => void; completing: Set<number> }) {
  const sir = useSir()
  // Everything visible at once: today's habits wrap into a grid (still-to-do first);
  // ones not due today collapse into a single quiet line rather than taking a card.
  const isDone = (h: Task) => doneIds.has(h.id) || completing.has(h.id)
  const dueToday = habits.filter((h) => isDone(h) || (h.due_date ?? '') <= today)
  const later = habits.filter((h) => !dueToday.includes(h))
    .sort((a, b) => (a.due_date ?? '').localeCompare(b.due_date ?? ''))
  const ordered = [...dueToday].sort((a, b) => Number(isDone(a)) - Number(isDone(b)))
  const doneCount = dueToday.filter(isDone).length
  return (
    <Card className="p-5">
      <div className="flex items-start justify-between gap-3">
        <SectionHeader label="Habits" title="Daily rhythm" />
        {dueToday.length > 0 && (
          <span className="mt-1 shrink-0 text-[12.5px] text-muted">
            {doneCount === dueToday.length ? `All seen to, ${sir}` : `${doneCount} of ${dueToday.length} today`}
          </span>
        )}
      </div>
      {ordered.length > 0 ? (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(118px,1fr))] gap-3">
          {ordered.map((h) => {
            const doneToday = isDone(h)
            return (
              <li key={h.id} className={cx('flex min-w-0 flex-col items-center rounded-2xl border px-3 py-3.5 text-center transition-colors',
                doneToday ? 'border-transparent bg-accent-soft' : 'border-line bg-sunk')}>
                <CheckCircle
                  checked={doneToday}
                  onChange={() => !doneToday && onToggle(h)}
                  disabled={doneToday}
                  label={doneToday ? `${h.title} — done today` : `Mark “${h.title}” done`}
                  color={h.area_color}
                  size={34}
                />
                <div className="mt-2 line-clamp-2 text-[13.5px] font-medium leading-tight text-ink">{h.title}</div>
                <div className="mt-1 text-[12px] text-muted">
                  {h.streak ? <span className="font-semibold text-accent">🔥 {h.streak}</span> : <span>start a streak</span>}
                </div>
              </li>
            )
          })}
        </ul>
      ) : (
        <p className="text-[13.5px] text-muted">No habits due today, {sir}.</p>
      )}
      {later.length > 0 && (
        <p className="mt-3 border-t border-line pt-3 text-[12.5px] leading-relaxed text-muted">
          <span className="label mr-1.5">Coming round</span>
          {later.map((h, i) => (
            <span key={h.id}>
              {i > 0 && ' · '}
              <span className="text-ink-2">{h.title}</span>{h.due_date ? ` ${relDay(h.due_date, today).toLowerCase()}` : ''}
            </span>
          ))}
        </p>
      )}
    </Card>
  )
}

function MetricMini({ m }: { m: Metric }) {
  const { version, today } = useData()
  const act = useAct()
  const { data: entries } = useLoad(() => api.entries(m.id, 30), [m.id, version])
  const [val, setVal] = useState('')
  const [busy, setBusy] = useState(false)
  const tone = trendTone(m.change_7d, m.direction)
  const toneCls = tone === 'good' ? 'text-good' : tone === 'bad' ? 'text-bad' : 'text-muted'
  const unit = m.unit ? ` ${m.unit}` : ''

  const log = async (e: React.FormEvent) => {
    e.preventDefault()
    const v = parseFloat(val)
    if (Number.isNaN(v)) return
    setBusy(true)
    const r = await act(() => api.logEntry(m.id, v), `Logged ${fmtNum(v)}${unit} for ${m.name}`)
    setBusy(false)
    if (r) setVal('')
  }

  const toTarget = useMemo(() => {
    if (m.to_target == null || m.target == null) return null
    if (Math.abs(m.to_target) < 0.05) return 'At target 🎉'
    return `${fmtNum(Math.abs(m.to_target))}${unit} to go`
  }, [m.to_target, m.target, unit])

  return (
    <div className="card p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="label truncate">{m.area_icon} {m.name}</div>
          <div className="mt-1 flex items-baseline gap-1.5">
            <span className="font-serif text-[28px] leading-none text-ink">{fmtNum(m.latest)}</span>
            <span className="text-[13px] text-muted">{m.unit}</span>
          </div>
          <div className="mt-1 flex flex-wrap gap-x-2 text-[12px]">
            {m.change_7d != null && <span className={toneCls}>{fmtDelta(m.change_7d)} this week</span>}
            {toTarget && <span className="text-muted">{toTarget}</span>}
          </div>
        </div>
        <Sparkline entries={entries ?? []} target={m.target} />
      </div>
      <form onSubmit={log} className="mt-3 flex items-center gap-2 border-t border-line pt-3">
        {m.logged_today ? (
          <span className="flex-1 text-[12.5px] text-good">✓ Logged today{m.latest_at ? ` at ${m.latest_at.slice(11, 16)}` : ''}</span>
        ) : (
          <span className="flex-1 text-[12.5px] text-muted">{m.latest_at ? `Last: ${fmtStamp(m.latest_at, today)}` : 'No entries yet'}</span>
        )}
        <label className="sr-only" htmlFor={`log-${m.id}`}>Log {m.name} today</label>
        <input
          id={`log-${m.id}`}
          className="input !min-h-[36px] !w-24 !py-1 text-right"
          type="number"
          inputMode="decimal"
          step="any"
          placeholder={m.logged_today ? 'Again' : 'Today'}
          value={val}
          onChange={(e) => setVal(e.target.value)}
        />
        <button className="btn btn-sm btn-primary" disabled={busy || val === ''}>Log</button>
      </form>
    </div>
  )
}

/** Things another member has passed along: the recipient decides whether to take them on. */
function Suggestions() {
  const { version, today, bump } = useData()
  const toast = useToast()
  const { data, setData } = useLoad(() => api.suggestions(), [version])
  const [busy, setBusy] = useState<number | null>(null)
  if (!data) return null
  const incoming = data.incoming.filter((x) => x.status === 'pending')
  // Recent ones I passed along, so I can see how they landed.
  const since = addDays(today, -7)
  const outgoing = data.outgoing.filter((x) => x.status === 'pending' || (x.answered_at ?? x.created_at).slice(0, 10) >= since).slice(0, 3)
  if (!incoming.length && !outgoing.length) return null

  const answer = async (x: Suggestion, accept: boolean) => {
    setBusy(x.id)
    try {
      const r = await api.answerSuggestion(x.id, accept)
      setData((d) => (d ? { ...d, incoming: d.incoming.filter((y) => y.id !== x.id) } : d))
      toast(r.message, 'good')
      bump()
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="mb-5 space-y-3">
      {incoming.map((x) => {
        const when = suggestionWhen(x.item, today)
        return (
          <Card key={x.id} className="animate-fade-up border-l-[3px] !border-l-brass p-4 md:p-5">
            <p className="font-serif text-[16px] italic text-muted">{x.from_name} wonders whether you might see to…</p>
            <h2 className="mt-1 text-[21px] leading-tight text-ink">{x.title}</h2>
            {when && <p className="mt-0.5 text-[13.5px] text-ink-2"><Icon name="clock" size={14} className="-mt-0.5 mr-1 inline text-muted" />{when.charAt(0).toUpperCase() + when.slice(1)}</p>}
            {x.notes && <p className="mt-2 whitespace-pre-line text-[14px] text-ink-2">{x.notes}</p>}
            <div className="mt-3 flex flex-wrap gap-2">
              <button className="btn btn-primary" disabled={busy === x.id} onClick={() => answer(x, true)}><Icon name="check" size={17} />I’ll see to it</button>
              <button className="btn btn-ghost" disabled={busy === x.id} onClick={() => answer(x, false)}>Not this time</button>
            </div>
          </Card>
        )
      })}
      {outgoing.length > 0 && (
        <ul className="space-y-0.5 px-1 text-[13px] text-muted">
          {outgoing.map((x) => (
            <li key={x.id} className="truncate">
              You suggested “{x.title}” to {x.to_name}
              {x.status === 'accepted' ? `; ${x.to_name} will see to it.` : x.status === 'declined' ? `; ${x.to_name} declined this time.` : '; awaiting a reply.'}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function TodaySkeleton() {
  return (
    <div className="space-y-5 pt-4" aria-busy="true" aria-label="Loading">
      <Skeleton className="h-4 w-40" />
      <Skeleton className="h-10 w-80 max-w-full" />
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">{[0, 1, 2, 3].map((i) => <Skeleton key={i} className="h-20" />)}</div>
      <div className="grid gap-5 lg:grid-cols-2"><Skeleton className="h-72" /><Skeleton className="h-72" /></div>
    </div>
  )
}
