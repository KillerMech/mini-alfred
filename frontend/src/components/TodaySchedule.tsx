import { useState } from 'react'
import { Link } from 'react-router-dom'
import { api } from '../api'
import type { Block, BlockStatus, DaySchedule } from '../types'
import { useData, useToast } from '../state'
import { useNowMin } from '../lib/hooks'
import { blockColor, fmtDuration, isContainer, spanLabel, toMin } from '../lib/schedule'
import { cx } from '../lib/format'
import { fmtTime } from '../lib/dates'
import { Card, DayStatusChip, Empty, SectionHeader } from './ui'
import { Icon } from './Icon'
import { PlanProgress } from './Planning'

/** Compact "Today's schedule" card for the Today page. */
export function TodaySchedule({ day }: { day: DaySchedule }) {
  const { today, plan, planJob } = useData()
  const now = useNowMin()
  const [showAll, setShowAll] = useState(false)
  const blocks = day.blocks
  const items = blocks.filter((b) => !isContainer(b))
  const bands = blocks.filter(isContainer)
  const current = items.find((b) => toMin(b.start) <= now && now < toMin(b.end) && b.status === 'planned')
    ?? items.find((b) => toMin(b.start) <= now && now < toMin(b.end))
  const next = items.find((b) => toMin(b.start) > now && b.status === 'planned')
  const lo = Math.min(...blocks.map((b) => toMin(b.start)), 8 * 60)
  const hi = Math.max(...blocks.map((b) => toMin(b.end)), 20 * 60)
  const pos = (m: number) => `${((m - lo) / (hi - lo)) * 100}%`
  const dayOver = items.length > 0 && items.every((b) => toMin(b.end) <= now || b.status !== 'planned')

  return (
    <Card className="p-5">
      <SectionHeader
        label="Today’s schedule"
        title={
          <span className="flex flex-wrap items-center gap-2">
            {current ? 'Right now' : next ? 'Up next' : items.length ? 'Your day' : 'No plan yet'}
            {day.status !== 'none' && <DayStatusChip status={day.status} small />}
          </span>
        }
        action={<Link to="/schedule" className="text-[13px] font-medium text-accent hover:underline">Schedule →</Link>}
      />

      {planJob && planJob.start_date <= today && <PlanProgress className="mb-3" />}

      {items.length === 0 && bands.length === 0 ? (
        !planJob && (
          <Empty icon="🗓️" title="Today isn’t planned yet" className="!py-4">
            <span className="block">Alfred can lay out your tasks around your commitments in about a minute.</span>
            <button className="btn btn-violet btn-sm mt-3" onClick={() => plan({ start_date: today, days: 1 })}>
              <Icon name="sparkle" size={15} />Plan today
            </button>
          </Empty>
        )
      ) : (
        <>
          {/* Day strip */}
          <div className="relative mb-4 h-3 overflow-hidden rounded-full bg-sunk" aria-hidden="true">
            {bands.map((b) => (
              <div key={'b' + b.id} className="absolute inset-y-0" style={{ left: pos(toMin(b.start)), width: `calc(${pos(toMin(b.end))} - ${pos(toMin(b.start))})`, background: `color-mix(in oklab, ${blockColor(b)} 18%, transparent)` }} />
            ))}
            {items.map((b) => (
              <div key={b.id} className="absolute inset-y-[2px] rounded-full" style={{
                left: pos(toMin(b.start)),
                width: `calc(${pos(toMin(b.end))} - ${pos(toMin(b.start))} - 2px)`,
                background: b.kind === 'anchor' ? 'var(--line-2)' : blockColor(b),
                opacity: b.status === 'planned' ? (toMin(b.end) <= now ? 0.35 : 0.85) : 0.3,
              }} />
            ))}
            {now >= lo && now <= hi && <div className="absolute inset-y-0 w-[2px] bg-ink" style={{ left: pos(now) }} />}
          </div>
          <div className="-mt-3 mb-3 flex justify-between text-[10.5px] text-muted" aria-hidden="true">
            <span>{fmtTime(`${Math.floor(lo / 60)}:00`)}</span><span>{fmtTime(`${Math.floor(hi / 60) % 24}:00`)}</span>
          </div>

          {current && <NowBlock b={current} now={now} />}
          {next && <BlockLine b={next} label={`Next · in ${fmtDuration(toMin(next.start) - now)}`} />}
          {dayOver && !current && <p className="text-[14px] text-muted">That’s the planned day done. 🌙 Nice work.</p>}

          <button className="mt-2 inline-flex items-center gap-1 text-[13px] font-medium text-muted hover:text-ink" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>
            <Icon name="chevron" size={14} className={cx('transition-transform', showAll && 'rotate-90')} />
            Full day · {items.length} blocks{day.planned_minutes ? ` · ${fmtDuration(day.planned_minutes)}` : ''}
          </button>
          {showAll && (
            <ul className="mt-1 divide-y divide-line">
              {blocks.map((b) => <BlockLine key={b.id} b={b} past={toMin(b.end) <= now} as="li" />)}
            </ul>
          )}
        </>
      )}
    </Card>
  )
}

function useBlockStatus() {
  const toast = useToast()
  const { refresh, bump } = useData()
  return async (b: Block, s: BlockStatus) => {
    try {
      const r = await api.setBlockStatus(b.id, s)
      toast(r.message ?? (s === 'done' ? `✓ ${b.title}` : `Skipped ${b.title}`), s === 'done' ? 'good' : 'info')
      await refresh()
      bump()
    } catch (e) {
      toast(e instanceof Error ? e.message : String(e), 'bad')
    }
  }
}

function Actions({ b }: { b: Block }) {
  const setStatus = useBlockStatus()
  if (!['task', 'habit', 'focus', 'admin'].includes(b.kind) || b.status !== 'planned') return null
  return (
    <div className="flex shrink-0 gap-1">
      <button className="btn btn-sm btn-primary !px-2.5" onClick={() => setStatus(b, 'done')} aria-label={`Mark ${b.title} done`}><Icon name="check" size={15} /><span className="hidden sm:inline">Done</span></button>
      <button className="btn btn-sm btn-ghost !px-2.5" onClick={() => setStatus(b, 'skipped')} aria-label={`Skip ${b.title}`}>Skip</button>
    </div>
  )
}

function NowBlock({ b, now }: { b: Block; now: number }) {
  const c = blockColor(b)
  const s = toMin(b.start), e = toMin(b.end)
  const pct = Math.round(((now - s) / (e - s)) * 100)
  return (
    <div className="mb-2 rounded-2xl p-3.5" style={{ background: `color-mix(in oklab, ${c} 14%, var(--card))`, boxShadow: `inset 3px 0 0 ${c}` }}>
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="text-[12px] font-semibold uppercase tracking-wider" style={{ color: c }}>Now · {spanLabel(b.start, b.end)}</div>
          <div className={cx('mt-0.5 text-[17px] font-semibold leading-snug text-ink', b.status !== 'planned' && 'line-through opacity-60')}>{b.area_icon && b.kind === 'task' ? `${b.area_icon} ` : ''}{b.title}</div>
          {b.notes && <div className="mt-0.5 text-[13px] text-muted">{b.notes}</div>}
          <div className="mt-1 text-[12px] text-muted">{fmtDuration(e - now)} left</div>
        </div>
        <Actions b={b} />
      </div>
      <div className="mt-2 h-1 overflow-hidden rounded-full bg-card/70">
        <div className="h-full rounded-full" style={{ width: `${pct}%`, background: c }} />
      </div>
    </div>
  )
}

function BlockLine({ b, label, past, as: As = 'div' }: { b: Block; label?: string; past?: boolean; as?: 'div' | 'li' }) {
  const c = b.kind === 'anchor' ? 'var(--muted)' : blockColor(b)
  const done = b.status === 'done', skipped = b.status === 'skipped'
  return (
    <As className={cx('flex items-center gap-3 py-2', past && b.status === 'planned' && 'opacity-60')}>
      <span className="w-[74px] shrink-0 text-[12px] tabular-nums text-muted">{fmtTime(b.start)}</span>
      <span className="h-6 w-1 shrink-0 rounded-full" style={{ background: c, opacity: isContainer(b) ? 0.4 : 1 }} aria-hidden="true" />
      <div className="min-w-0 flex-1">
        {label && <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>}
        <div className={cx('truncate text-[14.5px]', b.kind === 'anchor' ? 'text-muted' : 'text-ink', (done || skipped) && 'line-through opacity-70')}>
          {done && <span className="mr-1 text-good">✓</span>}{b.title}
        </div>
      </div>
      {!past && <Actions b={b} />}
    </As>
  )
}
