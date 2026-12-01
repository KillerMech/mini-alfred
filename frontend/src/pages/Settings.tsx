import { useState } from 'react'
import { api } from '../api'
import type { Area } from '../types'
import { useAct, useData } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, ConfirmButton, Dot, ErrorNote, PageHeader, SectionHeader, Skeleton } from '../components/ui'
import { Icon } from '../components/Icon'
import { fmtTime } from '../lib/dates'

const SWATCHES = ['#9a4a24', '#922622', '#8e3b5c', '#5b3f86', '#2d4470', '#2f6b75', '#2f6a47', '#5f7a2e', '#b07d2c', '#5d5f72']

export default function Settings({ onLogout }: { onLogout: () => void }) {
  const { data: st, error, reload, loading } = useLoad(() => api.status(), [])
  const { areas } = useData()
  const [adding, setAdding] = useState(false)

  const logout = async () => {
    try { await api.logout() } finally { onLogout() }
  }

  return (
    <div className="animate-fade-up">
      <PageHeader eyebrow="Alfred" title="Settings" action={<button className="btn" onClick={logout}><Icon name="logout" size={17} />Sign out</button>} />

      <div className="grid gap-5 lg:grid-cols-2">
        <Card className="p-5">
          <SectionHeader label="System" title="Status" action={<button className="icon-btn" onClick={reload} aria-label="Refresh status"><Icon name="refresh" size={17} className={loading ? 'animate-spin' : ''} /></button>} />
          {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
          {!st && !error && <Skeleton className="h-40" />}
          {st && (
            <dl className="divide-y divide-line text-[14.5px]">
              <Row k="Local AI"><Dot on={st.llm} label={st.llm ? 'Online' : 'Offline'} /></Row>
              <Row k="Model"><code className="rounded bg-sunk px-1.5 py-0.5 text-[13px]">{st.model || '—'}</code></Row>
              <Row k="Telegram"><Dot on={st.telegram} label={st.telegram ? 'Connected' : 'Not configured'} /></Row>
              <Row k="Email"><Dot on={st.email} label={st.email ? 'Configured' : 'Not configured'} /></Row>
              <Row k="Morning briefing">{st.schedule.morning ? fmtTime(st.schedule.morning) : 'Off'}</Row>
              <Row k="Evening wrap-up">{st.schedule.evening ? fmtTime(st.schedule.evening) : 'Off'}</Row>
              <Row k="Timezone">{st.timezone}</Row>
            </dl>
          )}
          <p className="mt-3 text-[12.5px] text-muted">These are set in Alfred’s config file on the server.</p>
        </Card>

        <Card className="p-5">
          <SectionHeader label="Organize" title="Life areas" action={!adding && <button className="btn btn-sm" onClick={() => setAdding(true)}><Icon name="plus" size={15} />Add</button>} />
          <p className="-mt-1 mb-3 text-[13px] text-muted">Areas color-code your tasks, goals and metrics.</p>
          <ul className="divide-y divide-line">
            {adding && <AreaRow onDone={() => setAdding(false)} />}
            {areas.map((a) => <AreaRow key={a.id} area={a} />)}
          </ul>
        </Card>
      </div>
    </div>
  )
}

function Row({ k, children }: { k: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-3 py-2.5">
      <dt className="text-muted">{k}</dt>
      <dd className="text-right text-ink">{children}</dd>
    </div>
  )
}

function AreaRow({ area, onDone }: { area?: Area; onDone?: () => void }) {
  const act = useAct()
  const [editing, setEditing] = useState(!area)
  const [name, setName] = useState(area?.name ?? '')
  const [icon, setIcon] = useState(area?.icon ?? '')
  const [color, setColor] = useState(area?.color ?? SWATCHES[0])

  const cancel = () => {
    setEditing(false)
    setName(area?.name ?? ''); setIcon(area?.icon ?? ''); setColor(area?.color ?? SWATCHES[0])
    onDone?.()
  }
  const save = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!name.trim()) return
    const body = { name: name.trim(), icon: icon.trim(), color }
    const r = area ? await act(() => api.updateArea(area.id, body), 'Area saved') : await act(() => api.createArea(body), `Added ${body.name}`)
    if (r) { setEditing(false); onDone?.() }
  }

  if (!editing && area) {
    return (
      <li className="group flex items-center gap-3 py-2.5">
        <span className="flex h-9 w-9 items-center justify-center rounded-xl text-[18px]" style={{ background: `color-mix(in oklab, ${area.color} 18%, transparent)` }} aria-hidden="true">{area.icon}</span>
        <span className="flex-1 font-medium text-ink">{area.name}</span>
        <span className="h-3 w-3 rounded-full" style={{ background: area.color }} aria-hidden="true" />
        <button className="icon-btn" onClick={() => setEditing(true)} aria-label={`Edit ${area.name}`}><Icon name="edit" size={17} /></button>
        <ConfirmButton className="icon-btn" label={`Delete ${area.name}`} confirmText="Delete?" onConfirm={() => act(() => api.deleteArea(area.id), `Deleted ${area.name}`)}>
          <Icon name="trash" size={17} />
        </ConfirmButton>
      </li>
    )
  }
  return (
    <li className="py-3">
      <form onSubmit={save} className="space-y-3 rounded-2xl bg-sunk p-3">
        <div className="flex gap-2">
          <label className="w-16 shrink-0">
            <span className="sr-only">Emoji icon</span>
            <input className="input !bg-card text-center !text-[20px]" value={icon} onChange={(e) => setIcon(e.target.value)} placeholder="🏡" maxLength={8} />
          </label>
          <label className="flex-1">
            <span className="sr-only">Area name</span>
            <input className="input !bg-card" value={name} onChange={(e) => setName(e.target.value)} placeholder="Area name" autoFocus />
          </label>
        </div>
        <fieldset>
          <legend className="sr-only">Color</legend>
          <div className="flex flex-wrap items-center gap-2">
            {SWATCHES.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setColor(c)}
                aria-label={`Color ${c}`}
                aria-pressed={color.toLowerCase() === c}
                className="h-7 w-7 rounded-full transition-transform hover:scale-110"
                style={{ background: c, boxShadow: color.toLowerCase() === c ? `0 0 0 2px var(--sunk), 0 0 0 4px ${c}` : undefined }}
              />
            ))}
            <label className="ml-1 inline-flex items-center gap-1 text-[12px] text-muted">
              <input type="color" value={color} onChange={(e) => setColor(e.target.value)} className="h-7 w-9 cursor-pointer rounded border-0 bg-transparent" aria-label="Custom color" />
              Custom
            </label>
          </div>
        </fieldset>
        <div className="flex justify-end gap-2">
          <button type="button" className="btn btn-sm" onClick={cancel}>Cancel</button>
          <button className="btn btn-sm btn-primary" disabled={!name.trim()}>{area ? 'Save' : 'Add area'}</button>
        </div>
      </form>
    </li>
  )
}
