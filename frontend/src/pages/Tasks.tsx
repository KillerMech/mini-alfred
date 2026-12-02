import { useMemo, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { api } from '../api'
import type { Task, TaskKind } from '../types'
import { useData, useSir } from '../state'
import { useLoad } from '../lib/hooks'
import { useComplete } from '../components/useComplete'
import { TaskRow } from '../components/TaskRow'
import { KIND_INFO, TaskEditor } from '../components/TaskEditor'
import { Card, Empty, ErrorNote, PageHeader, Segmented, Skeleton } from '../components/ui'
import { Icon } from '../components/Icon'
import { addDays, fmtStamp } from '../lib/dates'
import { cx, plural } from '../lib/format'
import { effectiveWeight } from '../lib/weight'
import { cloth } from '../lib/schedule'

type Status = 'open' | 'done' | 'dropped'
type GroupBy = 'date' | 'area'
const KINDS: TaskKind[] = ['habit', 'task', 'todo']
const TAB_LABEL: Record<TaskKind, string> = { habit: 'Habits', task: 'Tasks', todo: 'To-dos' }

export default function Tasks() {
  const sir = useSir()
  const { today, areas, version } = useData()
  const [params, setParams] = useSearchParams()
  const view = (KINDS.includes(params.get('view') as TaskKind) ? params.get('view') : 'todo') as TaskKind
  const setView = (v: TaskKind) => setParams((p) => { p.set('view', v); return p }, { replace: true })
  const [status, setStatus] = useState<Status>('open')
  const [groupBy, setGroupBy] = useState<GroupBy>('date')
  const [q, setQ] = useState('')
  const [area, setArea] = useState<string | null>(null)
  const [editing, setEditing] = useState<Task | null>(null)
  const [creating, setCreating] = useState(false)
  const { data, error, loading, reload } = useLoad(() => api.tasks(status), [status, version])
  const { completing, complete } = useComplete()

  const counts = useMemo(() => {
    const c: Record<TaskKind, number> = { habit: 0, task: 0, todo: 0 }
    if (status === 'open') for (const t of data ?? []) c[t.kind] = (c[t.kind] ?? 0) + 1
    return c
  }, [data, status])

  const filtered = useMemo(() => {
    const needle = q.trim().toLowerCase()
    return (data ?? []).filter(
      (t) =>
        t.kind === view &&
        (!area || (area === '__none' ? !t.area : t.area === area)) &&
        (!needle || t.title.toLowerCase().includes(needle) || t.notes.toLowerCase().includes(needle)),
    )
  }, [data, q, area, view])

  const groups = useMemo((): Group[] => {
    if (status !== 'open') return groupByDone(filtered, today)
    if (view === 'habit') return groupHabits(filtered, today)
    if (view === 'todo') return groupTodos(filtered, today)
    return groupBy === 'area' ? groupByArea(filtered) : groupByDate(filtered, today)
  }, [filtered, status, view, groupBy, today])

  const total = filtered.length
  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="Habits · Tasks · To-dos"
        title="Your affairs"
        subtitle={KIND_INFO[view].blurb}
        action={<button className="btn btn-primary" onClick={() => setCreating(true)}><Icon name="plus" size={18} />New {KIND_INFO[view].noun}</button>}
      />

      <div className="mb-4 grid grid-cols-3 gap-2" role="tablist" aria-label="Kind">
        {KINDS.map((k) => (
          <button
            key={k}
            role="tab"
            aria-selected={view === k}
            onClick={() => setView(k)}
            className={cx('spine-tab flex items-center justify-center gap-2 rounded-xl px-2 py-2.5', view === k && 'spine-tab-on')}
          >
            <span aria-hidden="true">{KIND_INFO[k].icon}</span>
            <span className="font-serif text-[17px] font-semibold">{TAB_LABEL[k]}</span>
            {status === 'open' && counts[k] > 0 && <span className="spine-count">{counts[k]}</span>}
          </button>
        ))}
      </div>

      <div className="mb-4 flex flex-wrap items-center gap-3">
        <Segmented<Status>
          label="Status"
          value={status}
          onChange={setStatus}
          options={[{ value: 'open', label: 'Open' }, { value: 'done', label: 'Done' }, { value: 'dropped', label: 'Dropped' }]}
        />
        {status === 'open' && view === 'task' && (
          <Segmented<GroupBy>
            label="Group by"
            value={groupBy}
            onChange={setGroupBy}
            options={[{ value: 'date', label: 'By date' }, { value: 'area', label: 'By area' }]}
          />
        )}
        <div className="relative min-w-[200px] flex-1">
          <Icon name="search" size={17} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted" />
          <input className="input !pl-9" type="search" placeholder={`Search ${TAB_LABEL[view].toLowerCase()}`} aria-label="Search" value={q} onChange={(e) => setQ(e.target.value)} />
        </div>
      </div>

      {areas.length > 0 && (
        <div className="-mx-4 mb-5 flex gap-1.5 overflow-x-auto px-4 pb-1 scrollbar-none md:mx-0 md:flex-wrap md:px-0" role="group" aria-label="Filter by area">
          <button className="chip shrink-0" aria-pressed={area === null} onClick={() => setArea(null)}>All</button>
          {areas.map((a) => (
            <button key={a.id} className="chip shrink-0" aria-pressed={area === a.name} onClick={() => setArea(area === a.name ? null : a.name)}>
              <span className="h-2 w-2 rounded-full" style={{ background: cloth(a.color) }} aria-hidden="true" />
              {a.icon} {a.name}
            </button>
          ))}
          <button className="chip shrink-0" aria-pressed={area === '__none'} onClick={() => setArea(area === '__none' ? null : '__none')}>No area</button>
        </div>
      )}

      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <div className="space-y-3"><Skeleton className="h-40" /><Skeleton className="h-28" /></div>}

      {data && total === 0 && (
        <Card className="p-4">
          {q || area ? (
            <Empty icon="🔍" title={`Nothing matches, ${sir}`}>Perhaps a different search, or another area.</Empty>
          ) : status !== 'open' ? (
            <Empty icon="📜" title={status === 'done' ? 'Nothing completed yet' : 'Nothing dropped'}>The ledger is empty for now.</Empty>
          ) : view === 'habit' ? (
            <Empty icon="🔁" title="No habits yet">Vitamins, a walk, ten minutes of reading — small things, done often. Shall we add one?</Empty>
          ) : view === 'task' ? (
            <Empty icon="🕰️" title="No appointments on the books">Things with a set date and time will appear here.</Empty>
          ) : (
            <Empty icon="📋" title={`The list is clear, ${sir}`}>Anything that needs doing “eventually” belongs here. I’ll find time for it.</Empty>
          )}
        </Card>
      )}

      <div className="space-y-4">
        {groups.map((g) => (
          <Card key={g.key} className="px-5 pb-2 pt-4">
            <div className="mb-1 flex items-center justify-between gap-3">
              <h2 className={cx('label flex items-center gap-2', g.tone === 'bad' && '!text-bad')}>
                {g.color && <span className="h-2 w-2 rounded-full" style={{ background: g.color }} />}
                {g.title}
              </h2>
              <span className="text-[12px] text-muted">{g.note ?? g.items.length}</span>
            </div>
            <ul className="divide-y divide-line">
              {g.items.map((t) => (
                <TaskRow
                  key={t.id}
                  task={t}
                  today={today}
                  checked={completing.has(t.id)}
                  onToggle={status === 'open' ? () => complete(t) : undefined}
                  onOpen={() => setEditing(t)}
                  showDate={g.showDate ?? true}
                />
              ))}
            </ul>
          </Card>
        ))}
      </div>

      <TaskEditor open={!!editing} task={editing} onClose={() => setEditing(null)} />
      <TaskEditor
        open={creating}
        task={null}
        onClose={() => setCreating(false)}
        defaults={{ kind: view, ...(area && area !== '__none' ? { area } : {}) }}
      />
    </div>
  )
}

interface Group { key: string; title: string; items: Task[]; tone?: 'bad'; color?: string; showDate?: boolean; note?: string }

const minutes = (ts: Task[]) => ts.reduce((n, t) => n + (t.estimate_min ?? 0), 0)
const hm = (m: number) => (m >= 60 ? `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ''}` : `${m}m`)

function groupTodos(tasks: Task[], today: string): Group[] {
  const planned = tasks.filter((t) => t.do_date).sort((a, b) => (a.do_date! < b.do_date! ? -1 : a.do_date! > b.do_date! ? 1 : effectiveWeight(b) - effectiveWeight(a)))
  const backlog = tasks.filter((t) => !t.do_date).sort((a, b) => effectiveWeight(b) - effectiveWeight(a))
  const out: Group[] = []
  const late = planned.filter((t) => t.do_date! <= today)
  const ahead = planned.filter((t) => t.do_date! > today)
  if (late.length) out.push({ key: 'today', title: 'Planned for today', items: late })
  if (ahead.length) out.push({ key: 'planned', title: 'Planned ahead', items: ahead })
  if (backlog.length) {
    const m = minutes(backlog)
    out.push({ key: 'backlog', title: 'Backlog · most important first', items: backlog, note: `${plural(backlog.length, 'item')}${m ? ` · ~${hm(m)}` : ''}` })
  }
  return out
}

function groupHabits(tasks: Task[], today: string): Group[] {
  const sorted = [...tasks].sort((a, b) => (a.due_date ?? '9').localeCompare(b.due_date ?? '9'))
  const due = sorted.filter((t) => !t.due_date || t.due_date <= today)
  const later = sorted.filter((t) => t.due_date && t.due_date > today)
  const out: Group[] = []
  if (due.length) out.push({ key: 'due', title: 'Due today', items: due })
  if (later.length) out.push({ key: 'later', title: 'Done for now · coming round again', items: later })
  return out
}

function groupByDone(tasks: Task[], today: string): Group[] {
  const map = new Map<string, Task[]>()
  for (const t of tasks) {
    const d = t.completed_at?.slice(0, 10) ?? 'unknown'
    map.set(d, [...(map.get(d) ?? []), t])
  }
  return [...map.entries()]
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([d, items]) => ({ key: d, title: d === 'unknown' ? 'Earlier' : fmtStamp(d, today), items }))
}

function groupByDate(tasks: Task[], today: string): Group[] {
  const tomorrow = addDays(today, 1)
  const week = addDays(today, 7)
  const b: Record<string, Task[]> = { overdue: [], today: [], tomorrow: [], week: [], later: [], someday: [] }
  for (const t of tasks) {
    const d = t.due_date
    if (!d) b.someday.push(t)
    else if (d < today) b.overdue.push(t)
    else if (d === today) b.today.push(t)
    else if (d === tomorrow) b.tomorrow.push(t)
    else if (d <= week) b.week.push(t)
    else b.later.push(t)
  }
  const titles: Record<string, string> = { overdue: 'Overdue', today: 'Today', tomorrow: 'Tomorrow', week: 'This week', later: 'Later', someday: 'Unscheduled' }
  return Object.entries(b)
    .filter(([, v]) => v.length)
    .map(([k, items]) => ({ key: k, title: titles[k], items, tone: k === 'overdue' ? 'bad' : undefined, showDate: k !== 'today' && k !== 'tomorrow' }))
}

function groupByArea(tasks: Task[]): Group[] {
  const map = new Map<string, Group>()
  for (const t of tasks) {
    const k = t.area ?? '__none'
    if (!map.has(k)) map.set(k, { key: k, title: t.area ? `${t.area_icon ?? ''} ${t.area}` : 'No area', items: [], color: t.area_color ? cloth(t.area_color) : undefined })
    map.get(k)!.items.push(t)
  }
  return [...map.values()].sort((a, b) => (a.key === '__none' ? 1 : b.key === '__none' ? -1 : 0))
}
