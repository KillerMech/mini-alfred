import { useCallback, useState } from 'react'
import { api } from '../api'
import { useData, useToast } from '../state'
import type { Task } from '../types'

/** Optimistic task completion: the row checks off immediately; server message shown as a toast. */
export function useComplete(after?: () => void) {
  const [completing, setCompleting] = useState<Set<number>>(new Set())
  const toast = useToast()
  const { refresh, bump } = useData()
  const complete = useCallback(async (t: Task) => {
    if (completing.has(t.id)) return
    setCompleting((s) => new Set(s).add(t.id))
    try {
      const r = await api.completeTask(t.id)
      toast(r.message, 'good')
      await new Promise((res) => setTimeout(res, 350)) // let the check animation land
      await refresh()
      bump()
      after?.()
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
    } finally {
      setCompleting((s) => {
        const n = new Set(s)
        n.delete(t.id)
        return n
      })
    }
  }, [completing, toast, refresh, bump, after])
  return { completing, complete }
}
