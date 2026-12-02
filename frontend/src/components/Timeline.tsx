import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { blockColor, fmtMin, isContainer, KIND_META, layoutLanes, snap, spanLabel, timeRange, toMin, type TBlock } from '../lib/schedule'
import { cx } from '../lib/format'
import { useNowMin } from '../lib/hooks'

export interface TimelineDay { date: string; items: TBlock[] }

/** Another member's calendar, shown read-only in a muted strip down the right of each day. */
export interface TimelineOverlay { label: string; byDate: Record<string, TBlock[]> }

/** Share of each day column given to the overlay strip. */
const OVERLAY_FRAC = 0.38

interface Drag {
  b: TBlock
  mode: 'move' | 'resize'
  x0: number
  y0: number
  dMin: number
  dayIdx: number
  origIdx: number
  moved: boolean
}

/**
 * Columns of days on a shared vertical time axis.
 * Mouse users can drag blocks to move them (across days too) or drag the bottom edge to resize; 5-minute snapping.
 */
export function Timeline({ days, today, hourPx = 44, onBlock, onEmpty, onMove, header, selected, base, overlay }: {
  days: TimelineDay[]
  today: string
  hourPx?: number
  onBlock: (b: TBlock) => void
  onEmpty?: (date: string, minute: number) => void
  onMove?: (b: TBlock, date: string, start: string, end: string) => void
  header?: (date: string, index: number) => ReactNode
  selected?: string
  /** Planner window [startMin, endMin]; widened to fit blocks. */
  base?: [number, number]
  overlay?: TimelineOverlay
}) {
  const nowMin = useNowMin()
  const ppm = hourPx / 60
  const [lo, hi] = useMemo(
    () => timeRange([...days.flatMap((d) => d.items), ...(overlay ? days.flatMap((d) => overlay.byDate[d.date] ?? []) : [])], base),
    [days, base?.[0], base?.[1], overlay], // eslint-disable-line react-hooks/exhaustive-deps
  )
  // With an overlay, my own blocks keep the left part of each column.
  const own = overlay ? 1 - OVERLAY_FRAC : 1
  const height = (hi - lo) * ppm
  const cols = useRef<(HTMLDivElement | null)[]>([])
  const [drag, setDrag] = useState<Drag | null>(null)
  const suppressClick = useRef(false)

  const dragRef = useRef<Drag | null>(null)
  const setDragBoth = (d: Drag | null) => { dragRef.current = d; setDrag(d) }

  useEffect(() => {
    if (!drag) return
    const move = (e: PointerEvent) => {
      const d = dragRef.current
      if (!d) return
      const dy = e.clientY - d.y0, dx = e.clientX - d.x0
      let dayIdx = d.dayIdx
      if (d.mode === 'move') {
        const i = cols.current.findIndex((c) => { if (!c) return false; const r = c.getBoundingClientRect(); return e.clientX >= r.left && e.clientX <= r.right })
        if (i >= 0) dayIdx = i
      }
      setDragBoth({ ...d, dMin: snap(dy / ppm), dayIdx, moved: d.moved || Math.abs(dy) > 4 || Math.abs(dx) > 4 })
    }
    const up = () => {
      const d = dragRef.current
      setDragBoth(null)
      if (!d?.moved || !onMove) return
      suppressClick.current = true
      setTimeout(() => (suppressClick.current = false), 0)
      const [s, e] = previewSpan(d)
      const date = days[d.dayIdx]?.date ?? d.b.date
      if (s !== toMin(d.b.start) || e !== toMin(d.b.end) || date !== d.b.date) onMove(d.b, date, fmtMin(s), fmtMin(e))
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    return () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
    }
  }, [drag !== null, ppm, days, onMove]) // eslint-disable-line react-hooks/exhaustive-deps

  const startDrag = (e: React.PointerEvent, b: TBlock, mode: Drag['mode'], idx: number) => {
    if (e.pointerType !== 'mouse' || e.button !== 0 || b.virtual || !onMove) return
    e.preventDefault()
    e.stopPropagation()
    setDragBoth({ b, mode, x0: e.clientX, y0: e.clientY, dMin: 0, dayIdx: idx, origIdx: idx, moved: false })
  }

  const hours = []
  for (let m = Math.ceil(lo / 60) * 60; m < hi; m += 60) hours.push(m)

  return (
    <div className={cx('select-none', drag?.moved && 'cursor-grabbing')}>
      {header && (
        <div className="sticky top-0 z-30 flex bg-card/95 backdrop-blur" style={{ paddingLeft: 44 }}>
          {days.map((d, i) => <div key={d.date} className="min-w-0 flex-1 px-0.5">{header(d.date, i)}</div>)}
        </div>
      )}
      <div className="relative flex pt-2">
        {/* time gutter */}
        <div className="relative w-11 shrink-0" style={{ height }} aria-hidden="true">
          {hours.map((m) => (
            <div key={m} className="absolute right-2 -translate-y-1/2 text-[10.5px] font-medium tabular-nums text-muted" style={{ top: (m - lo) * ppm }}>
              {hourLabel(m)}
            </div>
          ))}
        </div>
        {days.map((d, idx) => {
          const isToday = d.date === today
          let items = d.items
          if (drag?.moved) {
            items = items.filter((b) => b.id !== drag.b.id)
            if (drag.dayIdx === idx) {
              const [s, e] = previewSpan(drag)
              items = [...items, { ...drag.b, start: fmtMin(s), end: fmtMin(e), _drag: true } as TBlock]
            }
          }
          const bands = items.filter(isContainer)
          const placed = layoutLanes(items.filter((b) => !isContainer(b)))
          return (
            <div
              key={d.date}
              ref={(el) => { cols.current[idx] = el }}
              className={cx(
                'relative min-w-0 flex-1 border-l border-line',
                isToday && 'bg-accent-soft/40',
                selected === d.date && days.length > 1 && 'bg-card/60',
                onEmpty && 'cursor-copy',
              )}
              style={{
                height,
                backgroundImage: `repeating-linear-gradient(to bottom, var(--line) 0 1px, transparent 1px ${hourPx}px)`,
                backgroundPositionY: `${((Math.ceil(lo / 60) * 60 - lo) * ppm)}px`,
              }}
              onClick={(e) => {
                if (!onEmpty || e.target !== e.currentTarget || suppressClick.current) return
                const r = e.currentTarget.getBoundingClientRect()
                const m = lo + (e.clientY - r.top) / ppm
                onEmpty(d.date, Math.max(lo, Math.floor(m / 15) * 15))
              }}
              role="group"
              aria-label={`Schedule for ${d.date}`}
            >
              {bands.map((b) => {
                const c = blockColor(b)
                return (
                  <div
                    key={'band' + b.id}
                    className="pointer-events-none absolute left-0 rounded-md"
                    style={{
                      right: `${(1 - own) * 100}%`,
                      top: (toMin(b.start) - lo) * ppm,
                      height: (toMin(b.end) - toMin(b.start)) * ppm,
                      background: `color-mix(in oklab, ${c} 8%, transparent)`,
                      borderLeft: `2px dashed color-mix(in oklab, ${c} 55%, transparent)`,
                    }}
                  >
                    <button
                      type="button"
                      onClick={(e) => { e.stopPropagation(); onBlock(b) }}
                      className="pointer-events-auto max-w-full truncate px-1.5 pt-0.5 text-left text-[10px] font-semibold uppercase tracking-wider hover:underline"
                      style={{ color: c }}
                      title={`${b.title} · ${spanLabel(b.start, b.end)} — ${b.area} tasks can go here`}
                    >
                      {b.area_icon} {b.title}
                    </button>
                  </div>
                )
              })}
              {placed.map(({ b, lane, lanes }) => {
                const top = (toMin(b.start) - lo) * ppm
                const h = Math.max((toMin(b.end) - toMin(b.start)) * ppm, 18)
                const inBand = bands.some((x) => toMin(x.start) <= toMin(b.start) && toMin(x.end) >= toMin(b.end))
                const left = inBand ? 6 : 2
                const dragging = (b as TBlock & { _drag?: boolean })._drag
                return (
                  <BlockChip
                    key={b.id + (dragging ? 'd' : '')}
                    b={b}
                    height={h}
                    dragging={!!dragging}
                    style={{
                      top,
                      height: h - 2,
                      left: `calc(${(lane / lanes) * own * 100}% + ${left}px)`,
                      width: `calc(${(own * 100) / lanes}% - ${left + 3}px)`,
                    }}
                    onClick={() => { if (!suppressClick.current) onBlock(b) }}
                    onPointerDown={(e) => startDrag(e, b, 'move', idx)}
                    onResizeDown={(e) => startDrag(e, b, 'resize', idx)}
                    draggable={!!onMove && !b.virtual}
                  />
                )
              })}
              {overlay && <OverlayStrip label={overlay.label} items={overlay.byDate[d.date] ?? []} lo={lo} ppm={ppm} showLabel={idx === 0 || days.length === 1} />}
              {isToday && nowMin >= lo && nowMin <= hi && (
                <div className="pointer-events-none absolute inset-x-0 z-20 flex items-center" style={{ top: (nowMin - lo) * ppm - 1 }} aria-label="Now">
                  <span className="-ml-1 h-2.5 w-2.5 rounded-full bg-bad" />
                  <span className="h-[2px] flex-1 bg-bad" />
                </div>
              )}
            </div>
          )
        })}
      </div>
    </div>
  )
}

function previewSpan(d: Drag): [number, number] {
  const s0 = toMin(d.b.start), e0 = toMin(d.b.end)
  if (d.mode === 'resize') return [s0, Math.min(1440, Math.max(s0 + 5, e0 + d.dMin))]
  const dur = e0 - s0
  const s = Math.max(0, Math.min(1440 - dur, s0 + d.dMin))
  return [s, s + dur]
}

function hourLabel(m: number) {
  const h = Math.floor(m / 60)
  if (h === 0 || h === 24) return '12a'
  if (h === 12) return '12p'
  return h < 12 ? `${h}a` : `${h - 12}p`
}

function BlockChip({ b, height, style, onClick, onPointerDown, onResizeDown, draggable, dragging }: {
  b: TBlock
  height: number
  style: React.CSSProperties
  onClick: () => void
  onPointerDown: (e: React.PointerEvent) => void
  onResizeDown: (e: React.PointerEvent) => void
  draggable: boolean
  dragging: boolean
}) {
  const c = blockColor(b)
  const fixed = b.kind === 'anchor'
  const done = b.status === 'done'
  const skipped = b.status === 'skipped'
  const tiny = height < 34
  return (
    <div
      className={cx(
        'group absolute z-10 overflow-hidden rounded-[7px] text-left transition-shadow',
        dragging ? 'z-40 shadow-lift ring-2 ring-accent' : 'hover:z-20 hover:shadow-soft',
        draggable && 'md:cursor-grab',
      )}
      style={{
        ...style,
        background: fixed
          ? 'repeating-linear-gradient(135deg, var(--sunk) 0 6px, var(--line) 6px 7px)'
          : skipped
            ? `repeating-linear-gradient(135deg, color-mix(in oklab, ${c} 6%, var(--card)) 0 6px, var(--card) 6px 10px)`
            : `color-mix(in oklab, ${c} 17%, var(--card))`,
        borderLeft: `3px solid ${fixed ? 'var(--muted)' : c}`,
        opacity: done ? 0.6 : skipped ? 0.65 : 1,
      }}
      onPointerDown={onPointerDown}
    >
      <button
        type="button"
        onClick={(e) => { e.stopPropagation(); onClick() }}
        className="absolute inset-0 h-full w-full px-1.5 py-0.5 text-left"
        aria-label={`${b.title}, ${spanLabel(b.start, b.end)}, ${KIND_META[b.kind]?.label ?? b.kind}${done ? ', done' : skipped ? ', skipped' : ''}`}
      >
        <div className={cx('flex items-start gap-1 leading-tight', tiny ? 'text-[10.5px]' : 'text-[11.5px]')}>
          {done && <span className="text-good" aria-hidden="true">✓</span>}
          <span className={cx('min-w-0 font-semibold', fixed ? 'text-muted' : 'text-ink', (done || skipped) && 'line-through', tiny ? 'truncate' : 'line-clamp-2')}>
            {b.title}
          </span>
        </div>
        {!tiny && <div className="truncate text-[10.5px] text-muted">{spanLabel(b.start, b.end)}</div>}
      </button>
      {draggable && (
        <div
          className="absolute inset-x-0 bottom-0 hidden h-2 cursor-ns-resize md:block"
          onPointerDown={(e) => { e.stopPropagation(); onResizeDown(e) }}
          aria-hidden="true"
        >
          <div className="mx-auto mt-[3px] h-[3px] w-6 rounded-full bg-ink/20 opacity-0 group-hover:opacity-100" />
        </div>
      )}
    </div>
  )
}

/** Someone else's day: muted, hatched, read-only. */
function OverlayStrip({ label, items, lo, ppm, showLabel }: { label: string; items: TBlock[]; lo: number; ppm: number; showLabel: boolean }) {
  const placed = layoutLanes(items)
  return (
    <div
      className="absolute inset-y-0 right-0 cursor-default border-l border-dashed border-violet/40 bg-violet-soft/35"
      style={{ width: `${OVERLAY_FRAC * 100}%` }}
      onClick={(e) => e.stopPropagation()}
      role="group"
      aria-label={`${label}’s calendar (read-only)`}
    >
      {showLabel && (
        <div className="truncate px-1 pt-0.5 text-[9.5px] font-semibold uppercase tracking-wider text-violet/80">{label}</div>
      )}
      {placed.map(({ b, lane, lanes }) => {
        const h = Math.max((toMin(b.end) - toMin(b.start)) * ppm, 16)
        const tiny = h < 30
        const off = b.status === 'skipped'
        return (
          <div
            key={b.id}
            className="absolute overflow-hidden rounded-[6px] px-1 py-0.5"
            style={{
              top: (toMin(b.start) - lo) * ppm,
              height: h - 2,
              left: `calc(${(lane / lanes) * 100}% + 2px)`,
              width: `calc(${100 / lanes}% - 4px)`,
              background: 'repeating-linear-gradient(135deg, color-mix(in oklab, var(--violet) 9%, var(--card)) 0 5px, color-mix(in oklab, var(--violet) 4%, var(--card)) 5px 9px)',
              borderLeft: '2px solid color-mix(in oklab, var(--violet) 45%, transparent)',
              opacity: b.status === 'done' || off ? 0.55 : 0.9,
            }}
            title={`${label}: ${b.title} · ${spanLabel(b.start, b.end)}`}
            aria-label={`${label}: ${b.title}, ${spanLabel(b.start, b.end)}`}
          >
            <div className={cx('leading-tight text-ink-2', tiny ? 'truncate text-[10px]' : 'line-clamp-2 text-[10.5px]', off && 'line-through')}>{b.title}</div>
            {!tiny && <div className="truncate text-[9.5px] text-muted">{spanLabel(b.start, b.end)}</div>}
          </div>
        )
      })}
    </div>
  )
}
