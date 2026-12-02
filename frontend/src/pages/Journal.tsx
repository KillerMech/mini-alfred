import { useMemo, useState } from 'react'
import { api } from '../api'
import type { Note, NoteKind } from '../types'
import { useAct, useData, useSir } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, ConfirmButton, Empty, ErrorNote, PageHeader, Segmented, Skeleton } from '../components/ui'
import { AreaSelect } from '../components/AreaSelect'
import { Icon } from '../components/Icon'
import { fmtLong, fmtTime } from '../lib/dates'
import { cx } from '../lib/format'

type Filter = 'all' | NoteKind
const KIND: Record<string, { icon: string; label: string; cls: string }> = {
  win: { icon: '🏆', label: 'Win', cls: 'bg-accent-soft text-accent' },
  journal: { icon: '📖', label: 'Journal', cls: 'bg-violet-soft text-violet' },
  note: { icon: '📝', label: 'Note', cls: 'bg-sunk text-ink-2' },
}

export default function Journal() {
  const { version } = useData()
  const [filter, setFilter] = useState<Filter>('all')
  const { data, error, loading, reload } = useLoad(() => api.notes(filter === 'all' ? undefined : filter), [filter, version])

  const byDay = useMemo(() => {
    const m = new Map<string, Note[]>()
    for (const n of data ?? []) {
      const d = n.created_at.slice(0, 10)
      m.set(d, [...(m.get(d) ?? []), n])
    }
    return [...m.entries()]
  }, [data])

  return (
    <div className="animate-fade-up">
      <PageHeader eyebrow="Reflect" title="Journal" subtitle="Wins, reflections and notes worth keeping." />
      <Composer />
      <div className="mb-5 mt-6">
        <Segmented<Filter>
          label="Filter notes"
          value={filter}
          onChange={setFilter}
          options={[
            { value: 'all', label: 'All' },
            { value: 'win', label: 'Wins' },
            { value: 'journal', label: 'Journal' },
            { value: 'note', label: 'Notes' },
          ]}
        />
      </div>
      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <div className="space-y-3"><Skeleton className="h-24" /><Skeleton className="h-24" /></div>}
      {data && data.length === 0 && (
        <Card className="p-4">
          <Empty icon={filter === 'win' ? '🏆' : '📖'} title={filter === 'win' ? 'No wins logged yet' : 'A blank page'}>
            {filter === 'win' ? 'Finished something hard? Shipped something small? Write it down — future you will thank you.' : 'A sentence a day is enough. Start above.'}
          </Empty>
        </Card>
      )}
      <div className="space-y-6">
        {byDay.map(([day, notes]) => (
          <section key={day}>
            <h2 className="label mb-2">{fmtLong(day)}</h2>
            <ul className="space-y-2.5">
              {notes.map((n) => <NoteCard key={n.id} n={n} />)}
            </ul>
          </section>
        ))}
      </div>
    </div>
  )
}

function NoteCard({ n }: { n: Note }) {
  const act = useAct()
  const k = KIND[n.kind] ?? KIND.note
  return (
    <li className="card group flex gap-3 p-4">
      <span className={cx('flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-[17px]', k.cls)} aria-hidden="true">{k.icon}</span>
      <div className="min-w-0 flex-1">
        <p className={cx('whitespace-pre-wrap break-words text-[15px] leading-relaxed text-ink', n.kind === 'journal' && 'font-serif text-[16px]')}>{n.text}</p>
        <div className="mt-1 flex flex-wrap gap-x-2 text-[12px] text-muted">
          <span>{k.label}</span>
          <span>· {fmtTime(n.created_at.slice(11, 16))}</span>
          {n.area && <span>· {n.area_icon} {n.area}</span>}
        </div>
      </div>
      <ConfirmButton className="icon-btn shrink-0 opacity-50 group-hover:opacity-100 focus:opacity-100" label="Delete note" confirmText="Delete?" onConfirm={() => act(() => api.deleteNote(n.id), 'Deleted')}>
        <Icon name="trash" size={16} />
      </ConfirmButton>
    </li>
  )
}

function Composer() {
  const sir = useSir()
  const act = useAct()
  const [text, setText] = useState('')
  const [kind, setKind] = useState<NoteKind>('win')
  const [area, setArea] = useState('')
  const [busy, setBusy] = useState(false)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!text.trim()) return
    setBusy(true)
    const r = await act(() => api.createNote(text.trim(), kind, area), kind === 'win' ? '🏆 Win logged. Nice.' : 'Saved')
    setBusy(false)
    if (r) setText('')
  }
  const placeholder = kind === 'win' ? 'What went well? Big or small…' : kind === 'journal' ? `How are you, ${sir} — really?` : 'Something to remember…'
  return (
    <Card className="p-4">
      <form onSubmit={submit}>
        <label htmlFor="note-text" className="sr-only">New entry</label>
        <textarea
          id="note-text"
          className={cx('input !border-transparent !bg-transparent !px-1 !text-[17px] !shadow-none', kind === 'journal' && 'font-serif')}
          rows={3}
          placeholder={placeholder}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void submit(e) }}
        />
        <div className="mt-2 flex flex-wrap items-center gap-2 border-t border-line pt-3">
          <Segmented<NoteKind>
            label="Entry type"
            value={kind}
            onChange={setKind}
            options={[{ value: 'win', label: '🏆 Win' }, { value: 'journal', label: '📖 Journal' }, { value: 'note', label: '📝 Note' }]}
          />
          <div className="w-40"><AreaSelect value={area} onChange={setArea} /></div>
          <div className="flex-1" />
          <button className="btn btn-primary" disabled={busy || !text.trim()}>Save</button>
        </div>
      </form>
    </Card>
  )
}
