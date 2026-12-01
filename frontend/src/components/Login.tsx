import { useState } from 'react'
import { api } from '../api'
import { Monogram } from './Layout'
import { Spinner } from './ui'

export function Login({ name, onDone }: { name: string; onDone: () => void }) {
  const [pw, setPw] = useState('')
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setErr(null)
    try {
      await api.login(pw)
      onDone()
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e))
      setBusy(false)
    }
  }
  return (
    <div className="flex min-h-dvh items-center justify-center px-5">
      <form onSubmit={submit} className="card animate-fade-up w-full max-w-sm px-7 py-9 text-center">
        <div className="mb-5 flex justify-center"><Monogram size={52} /></div>
        <div className="label">Alfred</div>
        <h1 className="mt-1 text-[30px] text-ink">Welcome home, sir.</h1>
        <p className="mt-1 font-serif text-[16px] italic text-muted">Your day is laid out and waiting{name ? `, ${name}` : ''}.</p>
        <hr className="brass-rule mx-auto mt-5 w-2/3" />
        <label className="mt-7 block text-left">
          <span className="field-label">Password</span>
          <input
            className="input"
            type="password"
            autoComplete="current-password"
            value={pw}
            onChange={(e) => setPw(e.target.value)}
            autoFocus
            aria-invalid={!!err}
          />
        </label>
        {err && <p role="alert" className="mt-2 text-left text-[13px] text-bad">{err === 'wrong password' ? 'I’m afraid that isn’t it, sir. Do try again.' : err}</p>}
        <button className="btn btn-primary mt-5 w-full" disabled={busy || !pw}>
          {busy ? <Spinner /> : 'Sign in'}
        </button>
      </form>
    </div>
  )
}
