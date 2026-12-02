import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Icon } from './Icon'
import { cx } from '../lib/format'

export function Card({ children, className = '', as: As = 'section' }: { children: ReactNode; className?: string; as?: 'section' | 'div' | 'article' | 'li' }) {
  return <As className={cx('card', className)}>{children}</As>
}

export function SectionHeader({ label, title, action, className = '' }: { label?: string; title?: ReactNode; action?: ReactNode; className?: string }) {
  return (
    <div className={cx('mb-3 flex items-end justify-between gap-3', className)}>
      <div className="min-w-0">
        {label && <div className="label">{label}</div>}
        {title && <h2 className="mt-0.5 text-[19px] leading-tight text-ink">{title}</h2>}
      </div>
      {action}
    </div>
  )
}

export function PageHeader({ eyebrow, title, subtitle, action }: { eyebrow?: string; title: ReactNode; subtitle?: ReactNode; action?: ReactNode }) {
  return (
    <header className="mb-6 flex flex-wrap items-end justify-between gap-4 pt-2 md:pt-4">
      <div className="min-w-0">
        {eyebrow && <div className="label mb-1">{eyebrow}</div>}
        <h1 className="text-[30px] leading-[1.1] text-ink md:text-[36px]">{title}</h1>
        {subtitle && <p className="mt-1.5 font-serif text-[17px] italic text-muted">{subtitle}</p>}
        <hr className="brass-rule mt-3 w-40 !bg-[linear-gradient(90deg,#b08d57,#d4af37_40%,transparent)]" />
      </div>
      {action && <div className="flex flex-wrap gap-2">{action}</div>}
    </header>
  )
}

export function Empty({ icon = '🌿', title, children, className = '' }: { icon?: string; title: string; children?: ReactNode; className?: string }) {
  return (
    <div className={cx('flex flex-col items-center px-6 py-8 text-center', className)}>
      <div className="mb-2 text-3xl" aria-hidden="true">{icon}</div>
      <div className="font-serif text-[17px] text-ink">{title}</div>
      {children && <div className="mt-1 max-w-sm text-[14px] text-muted">{children}</div>}
    </div>
  )
}

export function Spinner({ size = 18, className = '' }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" className={cx('animate-spin', className)} aria-hidden="true">
      <circle cx="12" cy="12" r="9" stroke="currentColor" strokeOpacity=".2" strokeWidth="3" fill="none" />
      <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" strokeWidth="3" fill="none" strokeLinecap="round" />
    </svg>
  )
}

export function Thinking({ label = 'Thinking' }: { label?: string }) {
  return (
    <span className="inline-flex items-center gap-2 text-muted">
      <span className="dot-bounce inline-flex gap-1 text-violet"><span /><span /><span /></span>
      {label}
    </span>
  )
}

export function Skeleton({ className = '' }: { className?: string }) {
  return <div className={cx('skeleton', className)} />
}

export function ErrorNote({ children, onRetry }: { children: ReactNode; onRetry?: () => void }) {
  return (
    <div role="alert" className="flex items-center justify-between gap-3 rounded-2xl bg-bad-soft px-4 py-3 text-[14px] text-bad">
      <span>{children}</span>
      {onRetry && <button className="btn btn-sm" onClick={onRetry}>Retry</button>}
    </div>
  )
}

/** Modal dialog: bottom sheet on phones, centered card on desktop. */
export function Modal({ open, onClose, title, children, footer, wide = false }: {
  open: boolean
  onClose: () => void
  title: ReactNode
  children: ReactNode
  footer?: ReactNode
  wide?: boolean
}) {
  const ref = useRef<HTMLDivElement>(null)
  const id = useId()
  useEffect(() => {
    if (!open) return
    const prev = document.activeElement as HTMLElement | null
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
      if (e.key === 'Tab' && ref.current) {
        const f = ref.current.querySelectorAll<HTMLElement>('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')
        if (!f.length) return
        const first = f[0], last = f[f.length - 1]
        if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() }
        else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
      }
    }
    document.addEventListener('keydown', onKey)
    const t = setTimeout(() => {
      const el = ref.current?.querySelector<HTMLElement>('[autofocus], input, textarea, select') ?? ref.current
      el?.focus()
    }, 30)
    const overflow = document.body.style.overflow
    document.body.style.overflow = 'hidden'
    return () => {
      document.removeEventListener('keydown', onKey)
      clearTimeout(t)
      document.body.style.overflow = overflow
      prev?.focus?.()
    }
  }, [open, onClose])
  if (!open) return null
  // Portal: page wrappers use fill-mode animations, which create stacking contexts that would trap the dialog under the tab bar.
  return createPortal(
    <div className="fixed inset-0 z-50 flex items-end justify-center md:items-center md:p-6">
      <div className="animate-fade-in absolute inset-0 bg-[#1a0f08]/50 backdrop-blur-[2px]" onClick={onClose} aria-hidden="true" />
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        tabIndex={-1}
        className={cx(
          'animate-sheet-up md:animate-fade-up relative flex max-h-[92dvh] w-full flex-col rounded-t-[14px] border-t-2 border-brass bg-card shadow-lift outline-none md:rounded-[10px] md:border md:border-brass/60',
          wide ? 'md:max-w-2xl' : 'md:max-w-lg',
        )}
      >
        <div className="mx-auto mt-2 h-1 w-10 rounded-full bg-line-2 md:hidden" aria-hidden="true" />
        <div className="flex items-center justify-between gap-3 px-5 pb-2 pt-3 md:pt-5">
          <h2 id={id} className="text-[23px] text-ink">{title}</h2>
          <button className="icon-btn -mr-2" onClick={onClose} aria-label="Close"><Icon name="x" /></button>
        </div>
        <hr className="brass-rule mx-5 mb-3" />
        <div className="flex-1 overflow-y-auto px-5 pb-4">{children}</div>
        {footer && <div className="safe-bottom flex flex-wrap items-center gap-2 border-t border-line px-5 py-3">{footer}</div>}
      </div>
    </div>,
    document.body,
  )
}

/** Two-step destructive button: first click arms, second confirms. */
export function ConfirmButton({ onConfirm, children, confirmText = 'Tap again to confirm', className = 'btn btn-sm btn-ghost btn-danger', label }: {
  onConfirm: () => void
  children: ReactNode
  confirmText?: string
  className?: string
  label?: string
}) {
  const [armed, setArmed] = useState(false)
  useEffect(() => {
    if (!armed) return
    const t = setTimeout(() => setArmed(false), 3000)
    return () => clearTimeout(t)
  }, [armed])
  return (
    <button
      type="button"
      className={cx(className, armed && '!bg-bad !text-white !border-bad')}
      aria-label={armed ? confirmText : label}
      onClick={() => (armed ? (setArmed(false), onConfirm()) : setArmed(true))}
    >
      {armed ? <span className="text-[12px]">{confirmText}</span> : children}
    </button>
  )
}

export function AreaTag({ name, icon, color, className = '' }: { name?: string | null; icon?: string | null; color?: string | null; className?: string }) {
  if (!name) return null
  return (
    <span
      className={cx('inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[12px] font-medium text-ink-2', className)}
      style={{ background: color ? `color-mix(in oklab, ${color} 14%, transparent)` : 'var(--sunk)' }}
    >
      {icon && <span aria-hidden="true">{icon}</span>}
      {name}
    </span>
  )
}

export function ProgressBar({ pct, color = 'var(--brass-grad)', className = '', label }: { pct: number; color?: string; className?: string; label?: string }) {
  const v = Math.max(0, Math.min(100, pct))
  return (
    <div
      className={cx('h-2 w-full overflow-hidden rounded-full bg-sunk shadow-[inset_0_1px_2px_rgba(60,35,15,.18)]', className)}
      role="progressbar"
      aria-valuenow={v}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-label={label}
    >
      <div className="h-full rounded-full transition-[width] duration-700 ease-out" style={{ width: `${v}%`, background: color }} />
    </div>
  )
}

export function ProgressRing({ pct, size = 64, stroke = 6, color = 'var(--brass)', children }: { pct: number; size?: number; stroke?: number; color?: string; children?: ReactNode }) {
  const v = Math.max(0, Math.min(100, pct))
  const r = (size - stroke) / 2
  const c = 2 * Math.PI * r
  return (
    <div className="relative inline-flex shrink-0 items-center justify-center" style={{ width: size, height: size }} role="img" aria-label={`${v}% complete`}>
      <svg width={size} height={size} className="-rotate-90">
        <circle cx={size / 2} cy={size / 2} r={r} stroke="var(--sunk)" strokeWidth={stroke} fill="none" />
        <circle
          cx={size / 2} cy={size / 2} r={r} stroke={color} strokeWidth={stroke} fill="none" strokeLinecap="round"
          strokeDasharray={c} strokeDashoffset={c * (1 - v / 100)}
          style={{ transition: 'stroke-dashoffset .8s ease-out' }}
        />
      </svg>
      <div className="absolute inset-0 flex items-center justify-center text-[13px] font-semibold text-ink">{children ?? `${v}%`}</div>
    </div>
  )
}

/** Big round satisfying checkbox. */
export function CheckCircle({ checked, onChange, label, color, size = 26, disabled }: {
  checked: boolean
  onChange: () => void
  label: string
  color?: string | null
  size?: number
  disabled?: boolean
}) {
  // Area colours are toned to book-cloth; unchecked rings are brass by default.
  const c = color ? `color-mix(in oklab, ${color} 72%, #6b4a2e)` : null
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={(e) => { e.stopPropagation(); onChange() }}
      className="group relative -m-2 flex shrink-0 items-center justify-center p-2"
    >
      <span
        className={cx(
          'flex items-center justify-center rounded-full border-2 transition-all duration-200',
          checked ? 'animate-pop border-transparent' : 'group-hover:scale-105',
        )}
        style={{
          width: size,
          height: size,
          borderColor: checked ? 'transparent' : c ?? 'var(--brass)',
          background: checked ? c ?? 'var(--brass-grad)' : 'transparent',
        }}
      >
        <svg width={size * 0.55} height={size * 0.55} viewBox="0 0 24 24" fill="none" stroke="white" strokeWidth="3.2" strokeLinecap="round" strokeLinejoin="round"
          className={cx('transition-opacity', checked ? 'opacity-100' : 'opacity-0 group-hover:opacity-30')}
          style={!checked ? { stroke: color ?? 'var(--muted)' } : undefined}
          aria-hidden="true"
        >
          <path d="M5 12l5 5L20 7" />
        </svg>
      </span>
    </button>
  )
}

export function Segmented<T extends string>({ value, onChange, options, label }: { value: T; onChange: (v: T) => void; options: { value: T; label: ReactNode }[]; label: string }) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} type="button" aria-pressed={value === o.value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  )
}

export function Field({ label, children, hint, className = '' }: { label: string; children: ReactNode; hint?: ReactNode; className?: string }) {
  // Wrapping in <label> associates the control without ids.
  return (
    <label className={cx('block', className)}>
      <span className="field-label">{label}</span>
      {children}
      {hint && <span className="mt-1 block text-[12px] text-muted">{hint}</span>}
    </label>
  )
}

export function Dot({ on, label }: { on: boolean; label?: string }) {
  return (
    <span className="inline-flex items-center gap-2">
      <span className={cx('relative inline-block h-2.5 w-2.5 rounded-full', on ? 'bg-good' : 'bg-bad')}>
        {on && <span className="absolute inset-0 animate-ping rounded-full bg-good opacity-30" />}
      </span>
      {label && <span>{label}</span>}
    </span>
  )
}

const DAY_STATUS_UI: Record<string, { label: string; cls: string }> = {
  none: { label: 'Not planned', cls: 'bg-sunk text-muted' },
  draft: { label: 'Draft', cls: 'bg-violet-soft text-violet' },
  edited: { label: 'Edited', cls: 'bg-accent-soft text-accent' },
  approved: { label: 'Approved', cls: 'bg-good-soft text-good' },
}

export function DayStatusChip({ status, small }: { status: string; small?: boolean }) {
  const s = DAY_STATUS_UI[status] ?? DAY_STATUS_UI.none
  return <span className={cx('inline-flex items-center whitespace-nowrap rounded-full font-sans font-semibold tracking-normal', small ? 'px-1.5 py-px text-[10px]' : 'px-2.5 py-0.5 text-[12px]', s.cls)}>{s.label}</span>
}

/** A small brass-and-leather switch with its label. */
export function Toggle({ on, onChange, children, disabled, className = '' }: {
  on: boolean
  onChange: (on: boolean) => void
  children: ReactNode
  disabled?: boolean
  className?: string
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className={cx('inline-flex min-h-[36px] items-center gap-2.5 rounded-lg py-1 text-left text-[14px] text-ink disabled:opacity-55', className)}
    >
      <span className={cx('relative h-[20px] w-9 shrink-0 rounded-full transition-colors', on ? 'bg-good' : 'bg-line-2')} aria-hidden="true">
        <span className={cx('absolute top-[2px] h-[16px] w-[16px] rounded-full bg-white shadow transition-all', on ? 'left-[18px]' : 'left-[2px]')} />
      </span>
      <span className="min-w-0">{children}</span>
    </button>
  )
}
