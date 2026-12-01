import type { Anchor, Area, Block, DaySchedule } from '../types'
import { addDays, parseDate } from './dates'

export const toMin = (hhmm: string) => {
  const [h, m] = hhmm.split(':').map(Number)
  return (h || 0) * 60 + (m || 0)
}
export const fmtMin = (m: number) => {
  const v = Math.max(0, Math.min(24 * 60, Math.round(m)))
  return `${String(Math.floor(v / 60)).padStart(2, '0')}:${String(v % 60).padStart(2, '0')}`
}
export const snap = (m: number, step = 5) => Math.round(m / step) * step

/** "9–10:30am", "11:30am–1pm" */
export function spanLabel(start: string, end: string): string {
  const part = (hhmm: string) => {
    const m = toMin(hhmm)
    const h = Math.floor(m / 60), mm = m % 60
    const h12 = h % 12 || 12
    return { txt: mm ? `${h12}:${String(mm).padStart(2, '0')}` : `${h12}`, ap: h < 12 || h === 24 ? 'am' : 'pm' }
  }
  const a = part(start), b = part(end)
  return a.ap === b.ap ? `${a.txt}–${b.txt}${b.ap}` : `${a.txt}${a.ap}–${b.txt}${b.ap}`
}

export function fmtDuration(min: number): string {
  if (min < 60) return `${min}m`
  const h = Math.floor(min / 60), m = min % 60
  return m ? `${h}h ${m}m` : `${h}h`
}

/** Monday of the week containing `iso`. */
export function weekStart(iso: string): string {
  const dow = (parseDate(iso).getDay() + 6) % 7
  return addDays(iso, -dow)
}

export const KINDS = ['task', 'habit', 'focus', 'admin', 'meal', 'break', 'buffer', 'anchor'] as const

export const KIND_META: Record<string, { label: string; color: string; icon: string }> = {
  // Muted book-cloth tones: cognac, bottle green, navy, slate, mustard, teal cloth, vellum, walnut.
  task: { label: 'Task', color: '#9a4a24', icon: '✓' },
  habit: { label: 'Habit', color: '#2f6a47', icon: '🔁' },
  focus: { label: 'Focus', color: '#34508a', icon: '🎯' },
  admin: { label: 'Admin', color: '#5d5f72', icon: '📥' },
  meal: { label: 'Meal', color: '#b07d2c', icon: '🍽️' },
  break: { label: 'Break', color: '#3e7470', icon: '☕' },
  buffer: { label: 'Buffer', color: '#a39276', icon: '⏳' },
  anchor: { label: 'Fixed', color: '#7a6a58', icon: '📌' },
}

/** Tone a user-chosen area colour down to sit with leather and brass (like dyed book-cloth). */
export const cloth = (c: string) => `color-mix(in oklab, ${c} 72%, #6b4a2e)`

/** Color for a block: area color for task/habit blocks, kind color otherwise. */
export function blockColor(b: Pick<Block, 'kind' | 'area_color'>): string {
  if ((b.kind === 'task' || b.kind === 'habit') && b.area_color) return cloth(b.area_color)
  if (b.kind === 'anchor' && b.area_color) return cloth(b.area_color)
  return KIND_META[b.kind]?.color ?? KIND_META.task.color
}

export const isContainer = (b: Block) => b.kind === 'anchor' && !!b.area && b.status !== 'skipped'

export const DAY_STATUS: Record<string, { label: string; cls: string }> = {
  none: { label: 'Not planned', cls: 'bg-sunk text-muted' },
  draft: { label: 'Draft', cls: 'bg-violet-soft text-violet' },
  edited: { label: 'Edited', cls: 'bg-accent-soft text-accent' },
  approved: { label: 'Approved', cls: 'bg-good-soft text-good' },
}

const WD = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun']
export const weekdayKey = (iso: string) => WD[(parseDate(iso).getDay() + 6) % 7]

/** Does this commitment normally fall on `iso` (ignoring days off)? */
export function anchorOnDay(a: Anchor, iso: string): boolean {
  if (!a.active) return false
  if (a.date) return a.date === iso
  return !!a.days && a.days.split(',').includes(weekdayKey(iso))
}

export const anchorOff = (a: Anchor, iso: string) => (a.skips ?? []).includes(iso)

/** Does this commitment apply on `iso` — scheduled and not taken off? */
export function anchorApplies(a: Anchor, iso: string): boolean {
  return anchorOnDay(a, iso) && !anchorOff(a, iso)
}

/** A block, possibly synthesized from an anchor (negative id, `virtual`). */
export type TBlock = Block & { virtual?: boolean }

/** Day blocks plus anchors not yet materialized as blocks (e.g. unplanned days). */
export function dayItems(day: DaySchedule, anchors: Anchor[], areas: Area[]): TBlock[] {
  const have = new Set(day.blocks.map((b) => b.anchor_id).filter(Boolean))
  const off = new Set(anchors.filter((a) => anchorOff(a, day.date)).map((a) => a.id))
  const color = (id: number | null) => areas.find((a) => a.id === id)?.color ?? null
  const virtual: TBlock[] = anchors
    .filter((a) => anchorApplies(a, day.date) && !have.has(a.id))
    .map((a) => ({
      id: -a.id,
      date: day.date,
      start: a.start,
      end: a.end,
      title: a.title,
      kind: 'anchor',
      task_id: null,
      anchor_id: a.id,
      notes: '',
      status: 'planned',
      pinged: false,
      area: a.area,
      area_icon: a.area_icon,
      area_color: a.area_color ?? color(a.area_id),
      virtual: true,
    }))
  // A commitment taken off this day may still have a block from an earlier plan — show it struck through until re-planned.
  const blocks = day.blocks.map((b) => (b.anchor_id && off.has(b.anchor_id) && b.status === 'planned' ? { ...b, status: 'skipped' as const, notes: 'Off this day' } : b))
  return [...blocks, ...virtual]
}

export interface Placed { b: TBlock; lane: number; lanes: number }

/** Assign side-by-side lanes to overlapping blocks. */
export function layoutLanes(blocks: TBlock[]): Placed[] {
  const sorted = [...blocks].sort((a, b) => toMin(a.start) - toMin(b.start) || toMin(b.end) - toMin(a.end))
  const out: Placed[] = []
  let cluster: Placed[] = []
  let clusterEnd = -1
  let laneEnds: number[] = []
  const flush = () => {
    const n = laneEnds.length || 1
    cluster.forEach((p) => (p.lanes = n))
    out.push(...cluster)
    cluster = []
    laneEnds = []
  }
  for (const b of sorted) {
    const s = toMin(b.start), e = Math.max(toMin(b.end), s + 10)
    if (cluster.length && s >= clusterEnd) flush()
    let lane = laneEnds.findIndex((end) => end <= s)
    if (lane === -1) { lane = laneEnds.length; laneEnds.push(e) } else laneEnds[lane] = e
    cluster.push({ b, lane, lanes: 1 })
    clusterEnd = Math.max(clusterEnd, e)
  }
  flush()
  return out
}

/** Visible time range in minutes, at least 06:00–22:00, widened to fit all items. */
export function timeRange(items: TBlock[], base: [number, number] = [360, 1320]): [number, number] {
  let lo = base[0], hi = base[1]
  for (const b of items) {
    lo = Math.min(lo, Math.floor(toMin(b.start) / 60) * 60)
    hi = Math.max(hi, Math.ceil(toMin(b.end) / 60) * 60)
  }
  return [Math.max(0, lo), Math.min(1440, hi)]
}

export function nowMinutes(): number {
  const d = new Date()
  return d.getHours() * 60 + d.getMinutes()
}

export function describeDays(days: string | null): string {
  if (!days) return ''
  const d = days.split(',')
  if (d.length === 7) return 'Every day'
  if (d.join(',') === 'mon,tue,wed,thu,fri') return 'Weekdays'
  if (d.join(',') === 'sat,sun') return 'Weekends'
  return d.map((x) => x[0].toUpperCase() + x.slice(1)).join(', ')
}
