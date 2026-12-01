import { useCallback, useEffect, useRef, useState } from 'react'

/** Load async data; re-runs when deps change. Keeps previous data while reloading. */
export function useLoad<T>(fn: () => Promise<T>, deps: unknown[]) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const seq = useRef(0)
  const fnRef = useRef(fn)
  fnRef.current = fn

  const reload = useCallback(async () => {
    const my = ++seq.current
    setLoading(true)
    try {
      const v = await fnRef.current()
      if (my === seq.current) {
        setData(v)
        setError(null)
      }
    } catch (e) {
      if (my === seq.current) setError(e instanceof Error ? e.message : String(e))
    } finally {
      if (my === seq.current) setLoading(false)
    }
  }, [])

  useEffect(() => {
    void reload()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps)

  return { data, setData, error, loading, reload }
}

/** Seconds elapsed while `active`. */
export function useElapsed(active: boolean): number {
  const [n, setN] = useState(0)
  useEffect(() => {
    if (!active) return
    setN(0)
    const start = Date.now()
    const id = setInterval(() => setN(Math.floor((Date.now() - start) / 1000)), 1000)
    return () => clearInterval(id)
  }, [active])
  return n
}

/** Current local time in minutes since midnight, ticking every 30s. */
export function useNowMin(): number {
  const get = () => { const d = new Date(); return d.getHours() * 60 + d.getMinutes() }
  const [n, setN] = useState(get)
  useEffect(() => {
    const id = setInterval(() => setN(get()), 30000)
    return () => clearInterval(id)
  }, [])
  return n
}

export function useMedia(query: string): boolean {
  const [m, setM] = useState(() => typeof window !== 'undefined' && window.matchMedia(query).matches)
  useEffect(() => {
    const mq = window.matchMedia(query)
    const on = () => setM(mq.matches)
    on()
    mq.addEventListener('change', on)
    return () => mq.removeEventListener('change', on)
  }, [query])
  return m
}
