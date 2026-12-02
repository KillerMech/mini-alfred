import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { api } from '../api'
import type { Area, Household, PersonSettings, ShareInput } from '../types'
import { useAct, useData, useToast } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, ConfirmButton, Dot, ErrorNote, Field, PageHeader, SectionHeader, Skeleton, Spinner, Toggle } from '../components/ui'
import { Icon } from '../components/Icon'
import { cx } from '../lib/format'
import { applyShare } from '../lib/household'

const SWATCHES = ['#9a4a24', '#922622', '#8e3b5c', '#5b3f86', '#2d4470', '#2f6b75', '#2f6a47', '#5f7a2e', '#b07d2c', '#5d5f72']

type HH = ReturnType<typeof useLoad<Household>>

export default function Settings({ onLogout }: { onLogout: () => void }) {
  const { data: st, error, reload, loading } = useLoad(() => api.status(), [])
  const hh = useLoad(() => api.household(), [])
  const { areas } = useData()
  const [adding, setAdding] = useState(false)

  const logout = async () => {
    try { await api.logout() } finally { onLogout() }
  }

  return (
    <div className="animate-fade-up">
      <PageHeader eyebrow="Alfred" title="Settings" action={<button className="btn" onClick={logout}><Icon name="logout" size={17} />Sign out</button>} />

      {hh.error && <div className="mb-5"><ErrorNote onRetry={hh.reload}>{hh.error}</ErrorNote></div>}
      <div className="grid gap-5 lg:grid-cols-2 [&>*]:min-w-0">
        {hh.data ? <ProfileCard key={hh.data.me.id} hh={hh.data} onSaved={hh.reload} /> : <Skeleton className="h-96" />}

        <div className="space-y-5">
          {hh.data ? <TelegramCard hh={hh} botReady={st?.telegram} /> : <Skeleton className="h-40" />}
          <Card className="p-5">
            <SectionHeader label="System" title="Status" action={<button className="icon-btn" onClick={reload} aria-label="Refresh status"><Icon name="refresh" size={17} className={loading ? 'animate-spin' : ''} /></button>} />
            {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
            {!st && !error && <Skeleton className="h-32" />}
            {st && (
              <dl className="divide-y divide-line text-[14.5px]">
                <Row k="Local AI"><Dot on={st.llm} label={st.llm ? 'Online' : 'Offline'} /></Row>
                <Row k="Model"><code className="rounded bg-sunk px-1.5 py-0.5 text-[13px]">{st.model || '—'}</code></Row>
                <Row k="Telegram bot"><Dot on={st.telegram} label={st.telegram ? 'Connected' : 'Not configured'} /></Row>
                <Row k="Outgoing email"><Dot on={st.email} label={st.email ? 'Configured' : 'Not configured'} /></Row>
                <Row k="Timezone">{st.timezone}</Row>
              </dl>
            )}
            <p className="mt-3 text-[12.5px] text-muted">These are set in Alfred’s config file on the server.</p>
          </Card>
        </div>

        <div className="lg:col-span-2">
          {hh.data ? <RoutineCard key={hh.data.me.id} initial={hh.data.me.settings} /> : <Skeleton className="h-80" />}
        </div>

        {hh.data ? <HouseholdCard hh={hh} /> : <Skeleton className="h-56" />}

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

// ------------------------------------------------------------------ you

const PRESETS = ['sir', 'ma’am', 'madam'] as const
const firstName = (n: string) => n.trim().split(/\s+/)[0] ?? ''
/** The server stores a plain apostrophe; show a typographic one. */
const pretty = (a: string) => a.replace(/'/g, '’')
const plain = (a: string) => a.replace(/’/g, "'")

type AddrMode = (typeof PRESETS)[number] | 'name' | 'other'
function addrMode(address: string, name: string): AddrMode {
  const a = pretty(address.trim())
  if ((PRESETS as readonly string[]).includes(a)) return a as AddrMode
  if (a && a === firstName(name)) return 'name'
  return 'other'
}

function ProfileCard({ hh, onSaved }: { hh: Household; onSaved: () => void }) {
  const { setAddress, bump } = useData()
  const toast = useToast()
  const [name, setName] = useState(hh.me.name)
  const [mode, setMode] = useState<AddrMode>(addrMode(hh.me.address, hh.me.name))
  const [other, setOther] = useState(addrMode(hh.me.address, hh.me.name) === 'other' ? hh.me.address : '')
  const [email, setEmail] = useState(hh.me.email)
  const [busy, setBusy] = useState(false)

  const address = mode === 'name' ? firstName(name) : mode === 'other' ? other.trim() : mode
  const dirty = name.trim() !== hh.me.name || plain(address) !== hh.me.address || email.trim() !== hh.me.email
  const valid = !!name.trim() && !!address

  const save = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!valid) return
    setBusy(true)
    try {
      const r = await api.updateProfile({ name: name.trim(), address: plain(address), email: email.trim() })
      setAddress(r.address)
      toast(`Very good, ${pretty(r.address)}.`, 'good')
      onSaved()
      bump()
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), 'bad')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card className="p-5">
      <SectionHeader label={`Signed in as ${hh.me.username}`} title="You" />
      <form onSubmit={save} className="space-y-4">
        <Field label="Your name">
          <input className="input" value={name} onChange={(e) => setName(e.target.value)} autoComplete="name" />
        </Field>
        <fieldset>
          <legend className="field-label">How Alfred addresses you</legend>
          <div className="flex flex-wrap gap-1.5">
            {PRESETS.map((p) => (
              <button key={p} type="button" className="chip" aria-pressed={mode === p} onClick={() => setMode(p)}>{p}</button>
            ))}
            <button type="button" className="chip" aria-pressed={mode === 'name'} onClick={() => setMode('name')} disabled={!firstName(name)}>
              By first name{firstName(name) ? ` · ${firstName(name)}` : ''}
            </button>
            <button type="button" className="chip" aria-pressed={mode === 'other'} onClick={() => setMode('other')}>Other…</button>
          </div>
          {mode === 'other' && (
            <input className="input mt-2" value={other} onChange={(e) => setOther(e.target.value)} placeholder="Doctor, captain, m’lady…" aria-label="How Alfred should address you" autoFocus />
          )}
          {address && <p className="mt-2 font-serif text-[15.5px] italic text-ink-2">“Good morning, {pretty(address)}.”</p>}
        </fieldset>
        <Field label="Email for briefings" hint="Leave blank and your morning and evening briefings are simply kept under Reports.">
          <input className="input" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="you@example.com" autoComplete="email" />
        </Field>
        <div className="flex justify-end">
          <button className="btn btn-primary" disabled={!dirty || !valid || busy}>{busy ? <Spinner /> : 'Save'}</button>
        </div>
      </form>
      <hr className="my-4 border-line" />
      <PasswordForm />
    </Card>
  )
}

function PasswordForm() {
  const toast = useToast()
  const [open, setOpen] = useState(false)
  const [cur, setCur] = useState('')
  const [next, setNext] = useState('')
  const [again, setAgain] = useState('')
  const [busy, setBusy] = useState(false)
  const short = next.length > 0 && next.length < 8
  const mismatch = again.length > 0 && again !== next
  const ok = !!cur && next.length >= 8 && next === again

  const close = () => { setOpen(false); setCur(''); setNext(''); setAgain('') }
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!ok) return
    setBusy(true)
    try {
      await api.changePassword(cur, next)
      toast('Your password has been changed.', 'good')
      close()
    } catch (err) {
      const m = err instanceof Error ? err.message : String(err)
      toast(m === 'current password is wrong' ? 'I’m afraid the current password isn’t right.' : m, 'bad')
    } finally {
      setBusy(false)
    }
  }

  if (!open) {
    return <button className="btn btn-sm" onClick={() => setOpen(true)}><Icon name="edit" size={15} />Change password</button>
  }
  return (
    <form onSubmit={submit} className="animate-fade-up space-y-3 rounded-2xl bg-sunk p-3">
      <div className="label">Change password</div>
      <Field label="Current password">
        <input className="input !bg-card" type="password" autoComplete="current-password" value={cur} onChange={(e) => setCur(e.target.value)} autoFocus />
      </Field>
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label="New password" hint={short ? 'At least 8 characters, if you please.' : undefined}>
          <input className="input !bg-card" type="password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.target.value)} aria-invalid={short} />
        </Field>
        <Field label="Once more" hint={mismatch ? 'These don’t match.' : undefined}>
          <input className="input !bg-card" type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} aria-invalid={mismatch} />
        </Field>
      </div>
      <div className="flex justify-end gap-2">
        <button type="button" className="btn btn-sm" onClick={close}>Cancel</button>
        <button className="btn btn-sm btn-primary" disabled={!ok || busy}>{busy ? <Spinner size={15} /> : 'Change password'}</button>
      </div>
    </form>
  )
}

// ------------------------------------------------------------------ telegram

function TelegramCard({ hh, botReady }: { hh: HH; botReady?: boolean }) {
  const act = useAct()
  const toast = useToast()
  const linked = !!hh.data?.me.telegram_linked
  const [code, setCode] = useState<{ code: string; expires_in_minutes: number } | null>(null)
  const [checking, setChecking] = useState(false)

  useEffect(() => { if (linked) setCode(null) }, [linked])

  const getCode = async () => {
    const r = await act(() => api.telegramCode())
    if (r) setCode(r)
  }
  const check = async () => {
    setChecking(true)
    try {
      const h = await api.household()
      hh.setData(h)
      toast(h.me.telegram_linked ? 'Telegram is linked. I shall write to you there.' : 'Not yet, I’m afraid. Do send the code to the bot, then check again.', h.me.telegram_linked ? 'good' : 'info')
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), 'bad')
    } finally {
      setChecking(false)
    }
  }
  const unlink = async () => {
    const r = await act(() => api.telegramUnlink(), 'Telegram unlinked.')
    if (r) void hh.reload()
  }

  return (
    <Card className="p-5">
      <SectionHeader label="Messages" title="Telegram" action={<Dot on={linked} label={linked ? 'Linked' : 'Not linked'} />} />
      {linked ? (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-[14px] text-ink-2">Reminders, check-ins and briefings reach you on Telegram.</p>
          <ConfirmButton className="btn btn-sm btn-ghost btn-danger" label="Unlink Telegram" confirmText="Unlink?" onConfirm={unlink}>Unlink</ConfirmButton>
        </div>
      ) : code ? (
        <div className="animate-fade-up space-y-3">
          <p className="text-[14px] text-ink-2">From your own Telegram account, send this to the bot:</p>
          <div className="rounded-xl border border-line bg-sunk px-4 py-3 text-center">
            <code className="select-all font-mono text-[20px] tracking-wider text-ink">/link {code.code}</code>
          </div>
          <p className="text-[12.5px] text-muted">The code keeps for {code.expires_in_minutes} minutes.</p>
          <div className="flex flex-wrap justify-end gap-2">
            <button className="btn btn-sm btn-ghost" onClick={() => setCode(null)}>Cancel</button>
            <button className="btn btn-sm" onClick={getCode}>New code</button>
            <button className="btn btn-sm btn-primary" onClick={check} disabled={checking}>{checking ? <Spinner size={15} /> : 'I’ve sent it'}</button>
          </div>
        </div>
      ) : (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="min-w-0 flex-1 text-[14px] text-ink-2">
            {botReady === false ? 'The Telegram bot isn’t configured on the server yet.' : 'Link your Telegram account to have reminders and check-ins sent to you there.'}
          </p>
          <button className="btn btn-sm btn-primary" onClick={getCode} disabled={botReady === false}><Icon name="send" size={15} />Link Telegram</button>
        </div>
      )}
    </Card>
  )
}

// ------------------------------------------------------------------ routine

const WEEKDAYS = [['mon', 'Monday'], ['tue', 'Tuesday'], ['wed', 'Wednesday'], ['thu', 'Thursday'], ['fri', 'Friday'], ['sat', 'Saturday'], ['sun', 'Sunday']] as const

function RoutineCard({ initial }: { initial: PersonSettings }) {
  const toast = useToast()
  const { bump } = useData()
  const [saved, setSaved] = useState(initial)
  const [f, setF] = useState(initial)
  const [busy, setBusy] = useState(false)
  const dirty = JSON.stringify(f) !== JSON.stringify(saved)
  const p = <K extends keyof PersonSettings['planner']>(k: K, v: PersonSettings['planner'][K]) => setF((x) => ({ ...x, planner: { ...x.planner, [k]: v } }))
  const s = <K extends keyof PersonSettings['schedule']>(k: K, v: PersonSettings['schedule'][K]) => setF((x) => ({ ...x, schedule: { ...x.schedule, [k]: v } }))
  const badWindow = !!f.planner.day_start && !!f.planner.day_end && f.planner.day_end <= f.planner.day_start
  const times = [f.planner.day_start, f.planner.day_end, f.schedule.morning, f.schedule.evening, f.schedule.checkin]
  const valid = times.every((t) => /^\d{2}:\d{2}$/.test(t)) && !badWindow

  const save = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!valid) return
    setBusy(true)
    try {
      const body = { ...f, planner: { ...f.planner, default_estimate: Math.max(5, Math.round(f.planner.default_estimate) || 30) } }
      const r = await api.saveSettings(body)
      setSaved(r)
      setF(r)
      toast('Very good. Your routine is noted.', 'good')
      bump()
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), 'bad')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card className="p-5">
      <SectionHeader label="Planning & briefings" title="Your routine" />
      <form onSubmit={save}>
        <div className="grid gap-6 lg:grid-cols-2">
          <div className="space-y-3">
            <div className="label">Your day</div>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Day begins"><input className="input" type="time" required value={f.planner.day_start} onChange={(e) => p('day_start', e.target.value)} /></Field>
              <Field label="Day ends"><input className="input" type="time" required value={f.planner.day_end} onChange={(e) => p('day_end', e.target.value)} aria-invalid={badWindow} /></Field>
            </div>
            {badWindow && <p className="-mt-1 text-[12.5px] text-bad">The day ought to end after it begins.</p>}
            <Field label="Routine preferences" hint="Handed to Alfred whenever he plans your days.">
              <textarea className="input" rows={4} value={f.planner.preferences} onChange={(e) => p('preferences', e.target.value)}
                placeholder="Deep work before noon · gym at seven · nothing after six in the evening" />
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Draft next week on" hint="In the evening.">
                <select className="input" value={f.planner.week_day} onChange={(e) => p('week_day', e.target.value)}>
                  {WEEKDAYS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                </select>
              </Field>
              <Field label="Usual task length" hint="Minutes, when none is given.">
                <input className="input" type="number" min={5} max={480} step={5} value={f.planner.default_estimate || ''} onChange={(e) => p('default_estimate', Number(e.target.value))} />
              </Field>
            </div>
            <Toggle on={f.planner.ping_blocks} onChange={(v) => p('ping_blocks', v)}>A Telegram nudge as each block begins</Toggle>
          </div>

          <div className="space-y-3">
            <div className="label">Briefings & check-ins</div>
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
              <Field label="Morning briefing"><input className="input" type="time" required value={f.schedule.morning} onChange={(e) => s('morning', e.target.value)} /></Field>
              <Field label="Evening wrap-up"><input className="input" type="time" required value={f.schedule.evening} onChange={(e) => s('evening', e.target.value)} /></Field>
              <Field label="Day’s check-in"><input className="input" type="time" required value={f.schedule.checkin} onChange={(e) => s('checkin', e.target.value)} /></Field>
            </div>
            <p className="text-[12.5px] text-muted">Briefings go by email if you’ve given one above, and are always kept under Reports. The check-in comes by Telegram.</p>
            <div className="flex flex-col items-start">
              <Toggle on={f.schedule.morning_telegram} onChange={(v) => s('morning_telegram', v)}>A short morning summary on Telegram too</Toggle>
              <Toggle on={f.schedule.evening_checkin} onChange={(v) => s('evening_checkin', v)}>An evening reminder for numbers not yet logged</Toggle>
            </div>
          </div>
        </div>
        <div className="mt-4 flex justify-end gap-2 border-t border-line pt-4">
          {dirty && <button type="button" className="btn" onClick={() => setF(saved)}>Revert</button>}
          <button className="btn btn-primary" disabled={!dirty || !valid || busy}>{busy ? <Spinner /> : 'Save routine'}</button>
        </div>
      </form>
    </Card>
  )
}

// ------------------------------------------------------------------ household & sharing

function HouseholdCard({ hh }: { hh: HH }) {
  const toast = useToast()
  const { bump } = useData()
  const h = hh.data!
  const share = async (s: ShareInput, done: string) => {
    hh.setData((x) => (x ? applyShare(x, s) : x))
    try {
      await api.setShare(s)
      toast(done, 'good')
      bump()
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), 'bad')
      void hh.reload()
    }
  }

  return (
    <Card className="p-5">
      <SectionHeader label="Household" title="Sharing" />
      {h.members.length === 0 ? (
        <p className="text-[14px] text-ink-2">
          You’re the only member of this household. Others are added on the server with{' '}
          <code className="rounded bg-sunk px-1.5 py-0.5 text-[13px]">alfred user add &lt;username&gt; --name &lt;Name&gt;</code>;
          each has their own login and keeps their own affairs private unless they choose to share.
        </p>
      ) : (
        <div className="space-y-5">
          <div>
            <div className="label mb-1">Your calendar</div>
            <div className="flex flex-col items-start">
              {h.members.map((m) => {
                const on = h.calendar_shared_with.includes(m.id)
                return (
                  <Toggle key={m.id} on={on} onChange={(v) => share({ grantee: m.id, kind: 'calendar', on: v }, v ? `${m.name} can now see your calendar.` : `Your calendar is private from ${m.name} once more.`)}>
                    Share my calendar with {m.name}
                  </Toggle>
                )
              })}
            </div>
            <p className="mt-1 text-[12.5px] text-muted">They may look, but not touch.</p>
          </div>

          <div>
            <div className="label mb-1.5">Your lists</div>
            {h.my_lists.length === 0 ? (
              <p className="text-[13.5px] text-muted">You have no lists yet. <Link className="text-accent underline" to="/lists">Start one</Link>.</p>
            ) : (
              <ul className="divide-y divide-line">
                {h.my_lists.map((l) => (
                  <li key={l.id} className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5 py-2">
                    <span className="min-w-0 truncate font-medium text-ink">{l.name}</span>
                    <span className="flex flex-wrap gap-1.5" role="group" aria-label={`Share ${l.name} with`}>
                      {h.members.map((m) => {
                        const on = l.shared_with.includes(m.id)
                        return (
                          <button key={m.id} type="button" className="chip !min-h-[30px] text-[13px]" aria-pressed={on}
                            aria-label={`Share ${l.name} with ${m.name}`}
                            onClick={() => share({ grantee: m.id, kind: 'list', ref: l.id, on: !on }, on ? `“${l.name}” is no longer shared with ${m.name}.` : `${m.name} can now see and add to “${l.name}”.`)}>
                            {on && <Icon name="check" size={13} />}{m.name}
                          </button>
                        )
                      })}
                    </span>
                  </li>
                ))}
              </ul>
            )}
            <p className="mt-1 text-[12.5px] text-muted">Whoever you share a list with may tick off and add to it.</p>
          </div>

          <div>
            <div className="label mb-1">Shared with you</div>
            {h.calendars_shared_with_me.length ? (
              <ul className="space-y-1">
                {h.calendars_shared_with_me.map((m) => (
                  <li key={m.id} className="flex items-center gap-2 text-[14px] text-ink-2">
                    <Icon name="calendar" size={15} className="text-muted" />
                    <span className="flex-1">{m.name}’s calendar</span>
                    <Link className="text-[13px] font-medium text-accent hover:underline" to={`/schedule?of=${m.id}`}>View →</Link>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="text-[13.5px] text-muted">No one has shared a calendar with you.</p>
            )}
            <p className={cx('mt-1 text-[12.5px] text-muted')}>Lists shared with you appear on your <Link className="text-accent underline" to="/lists">Lists</Link> page.</p>
          </div>
        </div>
      )}
    </Card>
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
