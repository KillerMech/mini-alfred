import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { api, ApiError } from './api'
import type { AgentAction, Area, Dashboard, DaySchedule, Message, PlanRequest } from './types'
import { isoDate } from './lib/dates'

// ------------------------------------------------------------------ toasts

export type Tone = 'good' | 'bad' | 'info'
interface Toast { id: number; text: string; tone: Tone }
interface ToastCtx { toast: (text: string, tone?: Tone) => void }
const ToastContext = createContext<ToastCtx>({ toast: () => {} })

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<Toast[]>([])
  const nextId = useRef(1)
  const dismiss = useCallback((id: number) => setItems((v) => v.filter((t) => t.id !== id)), [])
  const toast = useCallback((text: string, tone: Tone = 'info') => {
    const id = nextId.current++
    setItems((v) => [...v.slice(-3), { id, text, tone }])
    setTimeout(() => dismiss(id), tone === 'bad' ? 6000 : 4200)
  }, [dismiss])
  const value = useMemo(() => ({ toast }), [toast])
  return (
    <ToastContext.Provider value={value}>
      {children}
      <div
        aria-live="polite"
        className="pointer-events-none fixed inset-x-0 bottom-[calc(76px+env(safe-area-inset-bottom))] z-[60] flex flex-col items-center gap-2 px-4 md:bottom-6"
      >
        {items.map((t) => (
          <button
            key={t.id}
            onClick={() => dismiss(t.id)}
            className={
              'pointer-events-auto animate-fade-up max-w-md rounded-lg px-4 py-3 text-left text-[14px] font-medium shadow-lift ' +
              (t.tone === 'bad'
                ? 'bg-bad text-white dark:text-[#18110c]'
                : 'leather border border-brass/50')
            }
          >
            {t.text}
          </button>
        ))}
      </div>
    </ToastContext.Provider>
  )
}
export const useToast = () => useContext(ToastContext).toast

// ------------------------------------------------------------------ data

interface ChatState {
  messages: Message[] | null
  pending: string | null
  lastActions: Record<number, AgentAction[]> // keyed by assistant message id (or negative temp id)
  error: string | null
  loadHistory: () => Promise<void>
  send: (text: string) => Promise<{ reply: string; actions: AgentAction[] } | null>
}

export interface PlanJob extends PlanRequest {
  start_date: string
  days: number
  startedAt: number
}

interface DataCtx {
  name: string
  /** How Alfred addresses the signed-in person ("sir", "ma'am", a first name…). */
  address: string
  setAddress: (a: string) => void
  dash: Dashboard | null
  dashError: string | null
  today: string
  areas: Area[]
  version: number
  refresh: () => Promise<void>
  /** Mark data stale everywhere: refreshes the dashboard and bumps `version` so pages reload. */
  bump: () => void
  chat: ChatState
  /** The running schedule-planning job (LLM, ~1 min per day), if any. */
  planJob: PlanJob | null
  plan: (req: PlanRequest & { start_date: string; days: number }) => Promise<DaySchedule[] | null>
}
const DataContext = createContext<DataCtx | null>(null)

export function DataProvider({ name, address: initialAddress, children }: { name: string; address: string; children: ReactNode }) {
  const [address, setAddress] = useState(initialAddress)
  const [dash, setDash] = useState<Dashboard | null>(null)
  const [dashError, setDashError] = useState<string | null>(null)
  const [version, setVersion] = useState(0)

  const refresh = useCallback(async () => {
    try {
      setDash(await api.dashboard())
      setDashError(null)
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) setDashError(e instanceof Error ? e.message : String(e))
    }
  }, [])
  const bump = useCallback(() => {
    setVersion((v) => v + 1)
    void refresh()
  }, [refresh])

  useEffect(() => {
    void refresh()
    // Refresh when the app comes back to the foreground (phone unlocked, tab switched).
    const onVis = () => document.visibilityState === 'visible' && bump()
    document.addEventListener('visibilitychange', onVis)
    const id = setInterval(() => document.visibilityState === 'visible' && void refresh(), 5 * 60 * 1000)
    return () => {
      document.removeEventListener('visibilitychange', onVis)
      clearInterval(id)
    }
  }, [refresh, bump])

  // ---- chat lives here so a slow reply survives navigating between pages
  const [messages, setMessages] = useState<Message[] | null>(null)
  const [pending, setPending] = useState<string | null>(null)
  const [lastActions, setLastActions] = useState<Record<number, AgentAction[]>>({})
  const [chatError, setChatError] = useState<string | null>(null)

  const loadHistory = useCallback(async () => {
    try {
      setMessages(await api.chatHistory())
    } catch (e) {
      setChatError(e instanceof Error ? e.message : String(e))
    }
  }, [])

  const send = useCallback(async (text: string) => {
    const t = text.trim()
    if (!t) return null
    setPending(t)
    setChatError(null)
    try {
      const r = await api.chat(t)
      let hist: Message[] | null = null
      try { hist = await api.chatHistory() } catch { /* fall back to local append */ }
      const now = new Date()
      const stamp = `${isoDate(now)} ${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`
      const list: Message[] = hist ?? [
        ...(messages ?? []),
        { id: -Date.now(), channel: 'web', role: 'user', content: t, created_at: stamp },
        { id: -Date.now() - 1, channel: 'web', role: 'assistant', content: r.reply, created_at: stamp },
      ]
      const lastAssistant = [...list].reverse().find((m) => m.role === 'assistant')
      if (lastAssistant && r.actions.length) setLastActions((a) => ({ ...a, [lastAssistant.id]: r.actions }))
      setMessages(list)
      bump()
      return r
    } catch (e) {
      setChatError(e instanceof Error ? e.message : String(e))
      return null
    } finally {
      setPending(null)
    }
  }, [messages, bump])

  const chat: ChatState = { messages, pending, lastActions, error: chatError, loadHistory, send }

  // ---- schedule planning also lives here: it can take several minutes
  const [planJob, setPlanJob] = useState<PlanJob | null>(null)
  const planRunning = useRef(false)
  const toastFn = useToast()
  const plan = useCallback(async (req: PlanRequest & { start_date: string; days: number }) => {
    if (planRunning.current) {
      toastFn('Alfred is already planning — hang tight.', 'info')
      return null
    }
    planRunning.current = true
    setPlanJob({ ...req, startedAt: Date.now() })
    try {
      const r = await api.plan(req)
      const unplaced = r.reduce((n, d) => n + d.unplaced.length, 0)
      toastFn(
        `🗓️ Planned ${r.length === 1 ? r[0].weekday : `${r.length} days`}` + (unplaced ? ` · ${unplaced} task${unplaced === 1 ? '' : 's'} didn’t fit` : ''),
        'good',
      )
      bump()
      return r
    } catch (e) {
      // The connection may drop (phone asleep) while the server keeps planning — reload whatever got saved.
      toastFn(`${e instanceof Error ? e.message : String(e)} — refresh in a minute to see any saved plan.`, 'bad')
      bump()
      return null
    } finally {
      planRunning.current = false
      setPlanJob(null)
    }
  }, [bump, toastFn])

  const value: DataCtx = {
    name: dash?.name ?? name,
    address,
    setAddress,
    dash,
    dashError,
    today: dash?.now.slice(0, 10) ?? isoDate(new Date()),
    areas: dash?.areas ?? [],
    version,
    refresh,
    bump,
    chat,
    planJob,
    plan,
  }
  return <DataContext.Provider value={value}>{children}</DataContext.Provider>
}

export function useData(): DataCtx {
  const c = useContext(DataContext)
  if (!c) throw new Error('useData outside DataProvider')
  return c
}

/** Run a mutation: toast errors, optionally toast success, then mark data stale. */
export function useAct() {
  const toast = useToast()
  const { bump } = useData()
  return useCallback(
    async <T,>(fn: () => Promise<T>, ok?: string | ((r: T) => string)): Promise<T | undefined> => {
      try {
        const r = await fn()
        if (ok) toast(typeof ok === 'function' ? ok(r) : ok, 'good')
        bump()
        return r
      } catch (e) {
        toast(e instanceof Error ? e.message : String(e), 'bad')
        return undefined
      }
    },
    [toast, bump],
  )
}

/** How Alfred addresses the signed-in person, typeset ("sir", "ma’am", "Sam"). */
export function useSir(): string {
  const c = useContext(DataContext)
  return (c?.address || 'sir').replace(/'/g, '’')
}
