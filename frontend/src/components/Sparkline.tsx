import type { MetricEntry } from '../types'

/** Tiny trend line (plain SVG). */
export function Sparkline({ entries, width = 120, height = 36, color = 'var(--brass)', target }: {
  entries: MetricEntry[]
  width?: number
  height?: number
  color?: string
  target?: number | null
}) {
  if (entries.length < 2) {
    return <div style={{ width, height }} className="flex items-center text-[11px] text-muted">{entries.length ? 'Need more data' : 'No data yet'}</div>
  }
  const vals = entries.map((e) => e.value)
  const lo = Math.min(...vals, ...(target != null ? [target] : []))
  const hi = Math.max(...vals, ...(target != null ? [target] : []))
  const span = hi - lo || 1
  const pad = 3
  const x = (i: number) => pad + (i / (vals.length - 1)) * (width - pad * 2)
  const y = (v: number) => pad + (1 - (v - lo) / span) * (height - pad * 2)
  const d = vals.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ')
  const last = vals.length - 1
  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} aria-hidden="true" className="overflow-visible">
      {target != null && (
        <line x1={0} x2={width} y1={y(target)} y2={y(target)} stroke="var(--muted)" strokeOpacity=".5" strokeDasharray="3 3" strokeWidth="1" />
      )}
      <path d={`${d} L${x(last)},${height} L${x(0)},${height} Z`} fill={color} opacity=".08" />
      <path d={d} fill="none" stroke={color} strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" />
      <circle cx={x(last)} cy={y(vals[last])} r="3.5" fill={color} stroke="var(--card)" strokeWidth="2" />
    </svg>
  )
}
