import { cx } from '../lib/format'
import { weightLabel, weightLevel } from '../lib/weight'

/** Tiny 5-step importance meter. Renders nothing for unweighted tasks unless `showEmpty`. */
export function ImportanceBar({ weight, showEmpty = false, size = 'sm', className = '' }: { weight: number | null; showEmpty?: boolean; size?: 'sm' | 'md'; className?: string }) {
  if (weight === null && !showEmpty) return null
  const lvl = weight === null ? 0 : weightLevel(weight)
  const hot = lvl >= 4
  const h = size === 'md' ? [5, 7, 9, 11, 13] : [3, 4.5, 6, 7.5, 9]
  const label = weight === null ? 'Importance: not weighted yet' : `Importance ${weight.toFixed(2)} · ${weightLabel(weight)}`
  return (
    <span className={cx('inline-flex items-end gap-[2px]', className)} title={label} role="img" aria-label={label}>
      {h.map((px, i) => (
        <span
          key={i}
          className={cx('rounded-[1px]', size === 'md' ? 'w-[4px]' : 'w-[3px]')}
          style={{
            height: px,
            background: i < lvl ? (hot ? 'linear-gradient(180deg, #d4af37, #8c6a2f)' : 'var(--brass)') : 'var(--line-2)',
            opacity: weight === null ? 0.6 : i < lvl && !hot ? 0.75 : 1,
          }}
        />
      ))}
    </span>
  )
}
