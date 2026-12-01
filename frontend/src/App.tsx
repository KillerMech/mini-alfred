import { useCallback, useEffect, useState } from 'react'
import { Navigate, Route, Routes } from 'react-router-dom'
import { api, onUnauthorized } from './api'
import { DataProvider, ToastProvider } from './state'
import { Layout } from './components/Layout'
import { Login } from './components/Login'
import { Spinner } from './components/ui'
import Today from './pages/Today'
import Tasks from './pages/Tasks'
import Schedule from './pages/Schedule'
import Goals from './pages/Goals'
import Tracking from './pages/Tracking'
import Lists from './pages/Lists'
import Chat from './pages/Chat'
import Journal from './pages/Journal'
import Reports from './pages/Reports'
import Settings from './pages/Settings'

type Auth = { state: 'loading' } | { state: 'out'; name: string } | { state: 'in'; name: string } | { state: 'error'; msg: string }

export default function App() {
  const [auth, setAuth] = useState<Auth>({ state: 'loading' })
  const check = useCallback(async () => {
    try {
      const me = await api.me()
      setAuth(me.authed ? { state: 'in', name: me.name } : { state: 'out', name: me.name })
    } catch (e) {
      setAuth({ state: 'error', msg: e instanceof Error ? e.message : String(e) })
    }
  }, [])
  useEffect(() => {
    void check()
    return onUnauthorized(() => setAuth((a) => ({ state: 'out', name: 'name' in a ? a.name : '' })))
  }, [check])

  if (auth.state === 'loading') {
    return <div className="flex min-h-dvh items-center justify-center text-muted"><Spinner size={24} /></div>
  }
  if (auth.state === 'error') {
    return (
      <div className="flex min-h-dvh flex-col items-center justify-center gap-3 px-6 text-center">
        <p className="font-serif text-xl text-ink">Can’t reach Alfred</p>
        <p className="text-muted">{auth.msg}</p>
        <button className="btn" onClick={() => { setAuth({ state: 'loading' }); void check() }}>Try again</button>
      </div>
    )
  }
  if (auth.state === 'out') {
    return <ToastProvider><Login name={auth.name} onDone={check} /></ToastProvider>
  }
  return (
    <ToastProvider>
      <DataProvider name={auth.name}>
        <Layout>
          <Routes>
            <Route path="/" element={<Today />} />
            <Route path="/checkin" element={<Today />} />
            <Route path="/schedule" element={<Schedule />} />
            <Route path="/tasks" element={<Tasks />} />
            <Route path="/goals" element={<Goals />} />
            <Route path="/tracking" element={<Tracking />} />
            <Route path="/lists" element={<Lists />} />
            <Route path="/alfred" element={<Chat />} />
            <Route path="/journal" element={<Journal />} />
            <Route path="/reports" element={<Reports />} />
            <Route path="/settings" element={<Settings onLogout={() => setAuth({ state: 'out', name: auth.name })} />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </Layout>
      </DataProvider>
    </ToastProvider>
  )
}
