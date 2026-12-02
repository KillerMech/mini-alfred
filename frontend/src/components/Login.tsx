import { useState } from 'react'
import { api } from '../api'
import { Monogram } from './Layout'
import { Spinner } from './ui'

const USER_KEY = 'alfred.username'
const remembered = () => {
  try { return localStorage.getItem(USER_KEY) ?? '' } catch { return '' }
}

export function Login({ onDone }: { onDone: () => void }) {
  const [username, setUsername] = useState(remembered)
  const [pw, setPw] = useState('')
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setErr(null)
    const u = username.trim().toLowerCase()
    try {
      await api.login(u, pw)
      try { localStorage.setItem(USER_KEY, u) } catch { /* private mode */ }
      onDone()
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e))
      setBusy(false)
    }
  }
  const wrong = err === 'wrong username or password' || err === 'wrong password'
  return (
    <div className="flex min-h-dvh items-center justify-center px-5">
      <form onSubmit={submit} className="card animate-fade-up w-full max-w-sm px-7 py-9 text-center">
        <div className="mb-5 flex justify-center"><Monogram size={52} /></div>
        <div className="label">Alfred</div>
        <h1 className="mt-1 text-[30px] text-ink">Welcome home.</h1>
        <p className="mt-1 font-serif text-[16px] italic text-muted">Your day is laid out and waiting.</p>
        <hr className="brass-rule mx-auto mt-5 w-2/3" />
        <label className="mt-7 block text-left">
          <span className="field-label">Username</span>
          <input
            className="input"
            autoComplete="username"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            autoFocus={!username}
            aria-invalid={wrong}
          />
        </label>
        <label className="mt-4 block text-left">
          <span className="field-label">Password</span>
          <input
            className="input"
            type="password"
            autoComplete="current-password"
            value={pw}
            onChange={(e) => setPw(e.target.value)}
            autoFocus={!!username}
            aria-invalid={wrong}
          />
        </label>
        {err && <p role="alert" className="mt-2 text-left text-[13px] text-bad">{wrong ? 'I’m afraid that isn’t quite right. Do try again.' : err}</p>}
        <button className="btn btn-primary mt-5 w-full" disabled={busy || !pw || !username.trim()}>
          {busy ? <Spinner /> : 'Sign in'}
        </button>
      </form>
    </div>
  )
}
