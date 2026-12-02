import { useCallback, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { api } from '../api'
import type { Checkin, CheckinAction, Task } from '../types'
import { useData, useToast, useSir } from '../state'
import { useLoad, useNowMin } from '../lib/hooks'
import { addDays, daysBetween, fmtShort, fmtTime } from '../lib/dates'
import { toMin } from '../lib/schedule'
import { weightLabel } from '../lib/weight'
import { cx, plural } from '../lib/format'
import { AreaTag, Card, Spinner } from './ui'
import { Icon } from './Icon'
import { ImportanceBar } from './Importance'

type Outcome = CheckinAction | 'later' | 'elsewhere'
interface Result { action: Outcome; pending: boolean; label: string }

const isRecurring = (t: Task) => !!t.recur

interface ActDef { action: CheckinAction; emoji: string; label: string; tone?: 'good' | 'muted' }
/** The choices offered depend on the kind of item. */
export function actionsFor(t: Task): ActDef[] {
  const done: ActDef = { action: 'done', emoji: '✅', label: 'Done', tone: 'good' }
  if (t.kind === 'habit') return [done, { action: 'cancel', emoji: '⏭', label: 'Skip today', tone: 'muted' }]
  const tomorrow: ActDef = { action: 'tomorrow', emoji: '➡️', label: 'Tomorrow' }
  if (t.kind === 'todo') return [done, tomorrow, { action: 'back', emoji: '📋', label: 'Back on the list' }, { action: 'cancel', emoji: '✖', label: 'Cancel', tone: 'muted' }]
  return [
    done, tomorrow, { action: 'week', emoji: '📅', label: 'In a week' },
    isRecurring(t) ? { action: 'cancel', emoji: '⏭', label: 'Skip this time', tone: 'muted' } : { action: 'cancel', emoji: '✖', label: 'Cancel', tone: 'muted' },
  ]
}

function outcomeLabel(t: Task, a: Outcome, date?: string): string {
  switch (a) {
    case 'done': return '✅ Done'
    case 'tomorrow': return '➡️ Tomorrow'
    case 'week': return '📅 In a week'
    case 'date': return `📅 ${date ? fmtShort(date) : 'Moved'}`
    case 'cancel': return isRecurring(t) ? '⏭ Skipped' : '✖ Cancelled'
    case 'back': return '📋 Back on the list'
    case 'later': return 'Left for now'
    case 'elsewhere': return 'Handled elsewhere'
  }
}

/** Full-screen end-of-day review. Walks through today's unfinished tasks, most important first. */
export function CheckinFlow({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { today, bump } = useData()
  const toast = useToast()
  const [queue, setQueue] = useState<Task[] | null>(null)
  const [doneToday, setDoneToday] = useState<Checkin['done_today']>([])
  const [results, setResults] = useState<Record<number, Result>>({})
  const [mode, setMode] = useState<'focus' | 'list'>('focus')
  const [picking, setPicking] = useState(false)
  const [pickDate, setPickDate] = useState('')
  const [error, setError] = useState<string | null>(null)
  const inflight = useRef(0)
  const [, force] = useState(0)

  const load = useCallback(async (initial: boolean) => {
    try {
      const c = await api.checkin()
      setDoneToday(c.done_today)
      if (initial) {
        setQueue(c.items)
        setResults({})
      } else {
        // Items resolved elsewhere (e.g. on Telegram) drop out of the server list.
        const still = new Set(c.items.map((t) => t.id))
        setResults((r) => {
          const n = { ...r }
          for (const t of queue ?? []) if (!still.has(t.id) && !n[t.id]) n[t.id] = { action: 'elsewhere', pending: false, label: 'Handled elsewhere' }
          return n
        })
      }
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [queue])

  useEffect(() => {
    if (!open) return
    setQueue(null)
    setPicking(false)
    void load(true)
    const prev = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    return () => { document.body.style.overflow = prev }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open])

  useEffect(() => {
    if (!open) return
    const onVis = () => document.visibilityState === 'visible' && void load(false)
    document.addEventListener('visibilitychange', onVis)
    window.addEventListener('focus', onVis)
    return () => { document.removeEventListener('visibilitychange', onVis); window.removeEventListener('focus', onVis) }
  }, [open, load])

  const close = useCallback(() => { bump(); onClose() }, [bump, onClose])
  useEffect(() => {
    if (!open) return
    const k = (e: KeyboardEvent) => e.key === 'Escape' && close()
    document.addEventListener('keydown', k)
    return () => document.removeEventListener('keydown', k)
  }, [open, close])

  const act = async (t: Task, action: Outcome, date?: string) => {
    setPicking(false)
    setResults((r) => ({ ...r, [t.id]: { action, pending: action !== 'later', label: outcomeLabel(t, action, date) } }))
    if (action === 'later' || action === 'elsewhere') return
    inflight.current++
    force((x) => x + 1)
    try {
      const r = await api.checkinAct(t.id, action, date)
      toast(r.message, action === 'done' ? 'good' : 'info')
      setResults((x) => ({ ...x, [t.id]: { ...x[t.id], pending: false } }))
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
      setResults((x) => { const n = { ...x }; delete n[t.id]; return n })
    } finally {
      inflight.current--
      force((x) => x + 1)
      if (inflight.current === 0) api.checkin().then((c) => setDoneToday(c.done_today)).catch(() => {})
    }
  }

  if (!open) return null
  const items = queue ?? []
  const pending = items.filter((t) => !results[t.id])
  const current = pending[0]
  const resolved = items.length - pending.length
  const finished = queue !== null && pending.length === 0

  return createPortal(
    <div className="animate-sheet-up fixed inset-0 z-50 overflow-y-auto bg-paper" role="dialog" aria-modal="true" aria-label="End-of-day check-in">
      <div className="mx-auto flex min-h-full max-w-lg flex-col px-4 pb-[max(24px,env(safe-area-inset-bottom))] pt-[max(12px,env(safe-area-inset-top))]">
        <header className="flex items-center gap-2 py-2">
          <button className="icon-btn -ml-2" onClick={close} aria-label="Close check-in"><Icon name="x" size={22} /></button>
          <div className="min-w-0 flex-1">
            <div className="label">End-of-day check-in</div>
            <div className="font-serif text-[18px] leading-tight text-ink">{fmtShort(today)}</div>
          </div>
          {!finished && items.length > 1 && (
            <div className="seg" role="group" aria-label="View">
              <button aria-pressed={mode === 'focus'} onClick={() => setMode('focus')}>One by one</button>
              <button aria-pressed={mode === 'list'} onClick={() => setMode('list')}>List</button>
            </div>
          )}
        </header>

        {items.length > 0 && !finished && (
          <div className="mb-5 mt-2">
            <div className="mb-1.5 flex justify-between text-[13px] text-muted">
              <span>{mode === 'focus' ? `${Math.min(resolved + 1, items.length)} of ${items.length}` : `${resolved} of ${items.length} reviewed`}</span>
              <span>{plural(pending.length, 'left', 'left')}</span>
            </div>
            <div className="h-1.5 overflow-hidden rounded-full bg-line">
              <div className="h-full rounded-full bg-violet transition-[width] duration-500" style={{ width: `${(resolved / items.length) * 100}%` }} />
            </div>
          </div>
        )}

        {error && <p role="alert" className="rounded-2xl bg-bad-soft px-4 py-3 text-[14px] text-bad">{error}</p>}
        {queue === null && !error && <div className="flex flex-1 items-center justify-center text-muted"><Spinner size={26} /></div>}

        {finished ? (
          <Summary items={items} results={results} doneToday={doneToday} busy={inflight.current > 0} onClose={close} />
        ) : mode === 'focus' && current ? (
          <div className="flex flex-1 flex-col">
            <TaskCard key={current.id} t={current} today={today} />
            <div className="mt-5 grid grid-cols-2 gap-3">
              {actionsFor(current).map((a) => (
                <BigButton key={a.action} tone={a.tone} emoji={a.emoji} label={a.label} onClick={() => act(current, a.action)} />
              ))}
            </div>
            {picking ? (
              <div className="animate-fade-up mt-3 flex gap-2">
                <label className="sr-only" htmlFor="ci-date">Move to date</label>
                <input id="ci-date" className="input flex-1" type="date" min={addDays(today, 1)} value={pickDate} onChange={(e) => setPickDate(e.target.value)} autoFocus />
                <button className="btn btn-primary" disabled={!pickDate} onClick={() => act(current, 'date', pickDate)}>Move</button>
                <button className="btn btn-ghost" onClick={() => setPicking(false)}>Cancel</button>
              </div>
            ) : (
              <div className="mt-3 flex justify-between">
                {current.kind !== 'habit' ? (
                  <button className="btn btn-ghost btn-sm" onClick={() => { setPickDate(addDays(today, 2)); setPicking(true) }}><Icon name="calendar" size={15} />Pick a date…</button>
                ) : <span />}
                <button className="btn btn-ghost btn-sm text-muted" onClick={() => act(current, 'later')}>Decide later</button>
              </div>
            )}
          </div>
        ) : mode === 'list' && !finished ? (
          <ul className="space-y-2.5">
            {items.map((t) => <ListRow key={t.id} t={t} today={today} result={results[t.id]} onAct={(a) => act(t, a)} />)}
          </ul>
        ) : null}
      </div>
    </div>,
    document.body,
  )
}

function dueLabel(t: Task, today: string): { text: string; bad: boolean } {
  if (t.kind === 'todo') {
    if (t.due_date && t.due_date <= today) return { text: t.due_date < today ? 'To-do · deadline passed' : 'To-do · deadline today', bad: t.due_date < today }
    if (t.do_date) return { text: t.do_date < today ? 'To-do · planned earlier' : 'To-do · planned for today', bad: false }
    return { text: 'To-do · on today’s schedule', bad: false }
  }
  if (t.kind === 'habit' && t.due_date && t.due_date <= today) return { text: `Habit${t.recur_text ? ` · ${t.recur_text}` : ''}`, bad: false }
  if (!t.due_date) return { text: 'On today’s schedule', bad: false }
  const n = daysBetween(t.due_date, today)
  if (n <= 0) return { text: t.due_time ? `Due today · ${fmtTime(t.due_time)}` : 'Due today', bad: false }
  return { text: n === 1 ? 'Due yesterday' : `${n} days overdue`, bad: true }
}

function TaskCard({ t, today }: { t: Task; today: string }) {
  const due = dueLabel(t, today)
  return (
    <Card className="animate-fade-up p-6">
      <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
        <AreaTag name={t.area} icon={t.area_icon} color={t.area_color} />
        <span className={cx('font-medium', due.bad ? 'text-bad' : 'text-muted')}>{due.text}</span>
        {t.recur_text && <span className="inline-flex items-center gap-1 text-muted"><Icon name="repeat" size={12} />{t.recur_text}</span>}
      </div>
      <h2 className="mt-3 text-[26px] leading-tight text-ink">{t.title}</h2>
      {t.notes && <p className="mt-2 text-[15px] text-muted">{t.notes}</p>}
      <div className="mt-4 flex items-center gap-2 text-[12.5px] text-muted">
        {t.weight !== null ? (
          <><ImportanceBar weight={t.weight} size="md" /> {weightLabel(t.weight)}</>
        ) : t.priority === 1 ? <span className="text-bad">High priority</span> : null}
        {t.estimate_min ? <span>· ~{t.estimate_min}m</span> : null}
        {t.goal && <span className="inline-flex items-center gap-1 text-violet"><Icon name="target" size={12} />{t.goal}</span>}
      </div>
    </Card>
  )
}

function BigButton({ emoji, label, onClick, tone }: { emoji: string; label: string; onClick: () => void; tone?: 'good' | 'muted' }) {
  return (
    <button
      onClick={onClick}
      className={cx(
        'flex min-h-[84px] flex-col items-center justify-center gap-1 rounded-[20px] border text-[15px] font-semibold shadow-soft transition-transform active:scale-[.97]',
        tone === 'good' ? 'border-[#1f4a31] bg-[#2e6343] text-[#f4ead3] shadow-[inset_0_1px_0_rgba(255,255,255,.15)] dark:border-[#4f8a63] dark:bg-[#356f4c]' : tone === 'muted' ? 'border-line bg-card text-muted' : 'border-line bg-card text-ink',
      )}
    >
      <span className="text-[24px] leading-none" aria-hidden="true">{emoji}</span>
      {label}
    </button>
  )
}

function ListRow({ t, today, result, onAct }: { t: Task; today: string; result?: Result; onAct: (a: CheckinAction) => void }) {
  const due = dueLabel(t, today)
  const btn = 'flex h-11 w-11 items-center justify-center rounded-xl border border-line bg-sunk text-[18px] transition-transform active:scale-95 hover:bg-card'
  return (
    <li className={cx('card flex flex-wrap items-center gap-x-3 gap-y-2 p-3 transition-opacity', result && 'opacity-60')}>
      <div className="min-w-[60%] flex-1">
        <div className={cx('text-[15px] font-medium leading-snug text-ink', result?.action === 'done' && 'line-through')}>{t.title}</div>
        <div className="flex items-center gap-2 text-[12px]">
          <span className={due.bad ? 'text-bad' : 'text-muted'}>{due.text}</span>
          <ImportanceBar weight={t.weight} />
        </div>
      </div>
      {result ? (
        <span className="flex items-center gap-1.5 text-[13px] font-medium text-ink-2">{result.pending && <Spinner size={12} />}{result.label}</span>
      ) : (
        <div className="ml-auto flex shrink-0 gap-1.5">
          {actionsFor(t).map((a) => (
            <button key={a.action} className={btn} onClick={() => onAct(a.action)} aria-label={`${a.label}: ${t.title}`} title={a.label}>{a.emoji}</button>
          ))}
        </div>
      )}
    </li>
  )
}

function Summary({ items, results, doneToday, busy, onClose }: { items: Task[]; results: Record<number, Result>; doneToday: Checkin['done_today']; busy: boolean; onClose: () => void }) {
  const sir = useSir()
  const count = (...a: Outcome[]) => items.filter((t) => results[t.id] && a.includes(results[t.id].action)).length
  const done = count('done'), moved = count('tomorrow', 'week', 'date', 'back'), cancelled = count('cancel'), later = count('later')
  const empty = items.length === 0
  return (
    <div className="animate-fade-up flex flex-1 flex-col items-center pt-6 text-center">
      <div className="text-[52px] leading-none" aria-hidden="true">{empty ? '✨' : done >= moved ? '🌙' : '🌒'}</div>
      <h2 className="mt-3 text-[30px] text-ink">{empty ? `Nothing left open, ${sir}.` : `The day is accounted for, ${sir}.`}</h2>
      <p className="mt-1 max-w-xs text-[15px] text-muted">
        {empty ? 'Everything from today is seen to. Do enjoy your evening.' : 'Tomorrow begins with a clean slate. I shall have it ready.'}
      </p>
      {!empty && (
        <div className="mt-6 grid w-full grid-cols-3 gap-2.5">
          <Stat n={done} label="done" cls="text-good" />
          <Stat n={moved} label="moved" cls="text-ink" />
          <Stat n={cancelled} label="dropped / skipped" cls="text-muted" />
        </div>
      )}
      {later > 0 && <p className="mt-3 text-[13px] text-muted">{plural(later, 'item')} left for later.</p>}
      <Card className="mt-6 w-full p-5 text-left">
        <div className="label mb-2 flex items-center gap-2">Completed today {busy && <Spinner size={12} />}</div>
        {doneToday.length ? (
          <ul className="space-y-1.5">
            {doneToday.map((d, i) => (
              <li key={i} className="flex items-center gap-2 text-[14.5px] text-ink">
                <Icon name="check" size={15} className="shrink-0 text-good" />
                <span className="min-w-0 flex-1 truncate">{d.area_icon ? `${d.area_icon} ` : ''}{d.title}</span>
                <span className="text-[12px] text-muted">{fmtTime(d.done_at.slice(11, 16))}</span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-[14px] text-muted">Nothing ticked off today — no matter, {sir}. Tomorrow is a fresh page.</p>
        )}
      </Card>
      <button className="btn btn-primary mt-6 w-full !min-h-[52px] text-[16px]" onClick={onClose}>Good night, {sir}.</button>
    </div>
  )
}

function Stat({ n, label, cls }: { n: number; label: string; cls: string }) {
  return (
    <div className="card px-2 py-4">
      <div className={cx('font-serif text-[34px] leading-none', cls)}>{n}</div>
      <div className="mt-1 text-[12px] text-muted">{label}</div>
    </div>
  )
}

/** Today-page card: appears from the check-in time onward, or late in the day when things are overdue. */
export function CheckinCard({ onOpen }: { onOpen: () => void }) {
  const sir = useSir()
  const { version, today } = useData()
  const now = useNowMin()
  const { data } = useLoad(() => api.checkin(), [version])
  if (!data) return null
  const at = toMin(data.time || '20:00')
  const overdue = data.items.some((t) => t.kind !== 'habit' && t.due_date && t.due_date < today)
  const show = now >= at || (overdue && now >= Math.min(at, 17 * 60))
  if (!show) return null
  if (data.items.length === 0) {
    return (
      <Card className="flex items-center gap-3 p-4">
        <span className="text-2xl" aria-hidden="true">🌙</span>
        <div className="min-w-0 flex-1">
          <div className="font-serif text-[17px] text-ink">The day is accounted for, {sir}.</div>
          <div className="text-[13px] text-muted">{data.done_today.length ? `${plural(data.done_today.length, 'thing')} done today.` : 'Nothing left open.'} Rest well.</div>
        </div>
      </Card>
    )
  }
  return (
    <section className="card relative overflow-hidden p-5" style={{ background: 'linear-gradient(135deg, var(--violet-soft), var(--card) 70%)' }}>
      <div className="label flex items-center gap-1.5 !text-violet"><Icon name="moon" size={13} />End of day · {fmtTime(data.time)}</div>
      <h2 className="mt-1 text-[22px] leading-tight text-ink">Shall we close the day, {sir}?</h2>
      <p className="mt-1 text-[14px] text-muted">
        {plural(data.items.length, 'thing')} still open{overdue ? ', some overdue' : ''}
        {data.done_today.length ? ` · ${data.done_today.length} done today` : ''}. A minute now makes tomorrow lighter.
      </p>
      <ul className="mt-3 flex flex-wrap gap-1.5">
        {data.items.slice(0, 3).map((t) => (
          <li key={t.id} className="inline-flex max-w-full items-center gap-1.5 rounded-full bg-card px-3 py-1 text-[13px] text-ink-2 shadow-soft">
            <span className="truncate">{t.title}</span>
          </li>
        ))}
        {data.items.length > 3 && <li className="px-1 py-1 text-[13px] text-muted">+{data.items.length - 3} more</li>}
      </ul>
      <button className="btn btn-violet mt-4 w-full !min-h-[48px] text-[15px] sm:w-auto" onClick={onOpen}>
        <Icon name="moon" size={17} />Review my day
      </button>
    </section>
  )
}
