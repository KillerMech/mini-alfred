import type { Task } from '../types'

export const WEIGHT_STEPS = [
  { v: 0.1, label: 'Trivial' },
  { v: 0.3, label: 'Nice-to-have' },
  { v: 0.5, label: 'Normal' },
  { v: 0.8, label: 'Important' },
  { v: 1.0, label: 'Vital' },
] as const

/** What the planner ranks by: the weight, else a default from the priority flag. */
export function effectiveWeight(t: Pick<Task, 'weight' | 'priority'>): number {
  return t.weight ?? (t.priority === 1 ? 0.8 : t.priority === 3 ? 0.2 : 0.5)
}

export function weightLabel(w: number): string {
  let best: (typeof WEIGHT_STEPS)[number] = WEIGHT_STEPS[0]
  for (const s of WEIGHT_STEPS) if (Math.abs(s.v - w) < Math.abs(best.v - w)) best = s
  return best.label
}

/** 1–5 */
export const weightLevel = (w: number) => Math.max(1, Math.min(5, Math.ceil(w * 5 - 1e-9)))
