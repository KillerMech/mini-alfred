import { useEffect, useState, type ReactNode } from 'react'
import { NavLink, useLocation } from 'react-router-dom'
import { Icon } from './Icon'
import { useData, useSir } from '../state'
import { cx } from '../lib/format'

interface NavItem { to: string; label: string; icon: string }
const NAV: NavItem[] = [
  { to: '/', label: 'Today', icon: 'sun' },
  { to: '/schedule', label: 'Schedule', icon: 'calendar' },
  { to: '/tasks', label: 'Tasks', icon: 'tasks' },
  { to: '/goals', label: 'Goals', icon: 'target' },
  { to: '/tracking', label: 'Tracking', icon: 'chart' },
  { to: '/lists', label: 'Lists', icon: 'list' },
  { to: '/alfred', label: 'Alfred', icon: 'chat' },
  { to: '/journal', label: 'Journal', icon: 'book' },
  { to: '/reports', label: 'Reports', icon: 'mail' },
  { to: '/settings', label: 'Settings', icon: 'settings' },
]
const TABS = ['/', '/schedule', '/tasks', '/alfred']
const MORE = NAV.filter((n) => !TABS.includes(n.to))

/** A wax seal bearing Alfred's initial. */
function Monogram({ size = 34 }: { size?: number }) {
  return (
    <span className="seal shrink-0" style={{ width: size, height: size, fontSize: size * 0.5 }} aria-hidden="true">
      A
    </span>
  )
}

export function Layout({ children }: { children: ReactNode }) {
  const sir = useSir()
  const { chat, planJob } = useData()
  const [moreOpen, setMoreOpen] = useState(false)
  const loc = useLocation()
  // Block bodies on purpose: newer browsers return a Promise from scrollTo(), which React would treat as a cleanup fn.
  useEffect(() => { setMoreOpen(false) }, [loc.pathname])
  useEffect(() => { window.scrollTo(0, 0) }, [loc.pathname])
  const moreActive = MORE.some((m) => loc.pathname.startsWith(m.to))

  return (
    <div className="min-h-dvh">
      <a href="#main" className="sr-only focus:not-sr-only focus:fixed focus:left-3 focus:top-3 focus:z-[70] focus:rounded-lg focus:bg-card focus:px-3 focus:py-2">
        Skip to content
      </a>

      {/* Desktop sidebar */}
      <aside className="leather stitched fixed inset-y-0 left-0 z-30 hidden w-60 flex-col border-r border-black/30 px-4 py-7 shadow-[4px_0_18px_-8px_rgba(30,12,4,.55)] md:flex">
        <div className="mb-2 flex flex-col items-center px-2">
          <div className="nameplate px-7 py-1.5 text-center">
            <div className="font-serif text-[24px] font-bold leading-none tracking-[.08em]">ALFRED</div>
          </div>
          <div className="mt-2 font-serif text-[14px] italic text-leather-ink/75">At your service</div>
        </div>
        <hr className="brass-rule mx-3 mb-5 mt-3" />
        <nav aria-label="Main" className="flex flex-col gap-0.5">
          {NAV.map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.to === '/'}
              className={({ isActive }) =>
                cx(
                  'flex items-center gap-3 rounded-md px-3 py-2.5 text-[14.5px] font-medium transition-colors',
                  isActive
                    ? 'brass text-[#24170c] shadow-[inset_0_1px_0_rgba(255,245,210,.55),0_1px_3px_rgba(0,0,0,.4)]'
                    : 'text-leather-ink/80 hover:bg-white/8 hover:text-leather-ink',
                )
              }
            >
              {({ isActive }) => (
                <>
                  <Icon name={n.icon} size={19} className={isActive ? '' : 'opacity-80'} />
                  {n.label}
                  {n.to === '/alfred' && chat.pending && <span className="ml-auto h-2 w-2 animate-pulse rounded-full bg-violet" aria-label="Alfred is thinking" />}
                  {n.to === '/schedule' && planJob && <span className="ml-auto h-2 w-2 animate-pulse rounded-full bg-violet" aria-label="Alfred is planning" />}
                </>
              )}
            </NavLink>
          ))}
        </nav>
        <div className="mt-auto flex items-center gap-2.5 px-3">
          <Monogram size={30} />
          <p className="font-serif text-[13.5px] italic leading-snug text-leather-ink/70">Kept privately, {sir} — on your own machine.</p>
        </div>
      </aside>

      <main id="main" className="mx-auto w-full max-w-5xl px-4 pb-[calc(96px+env(safe-area-inset-bottom))] pt-[max(12px,env(safe-area-inset-top))] md:pb-16 md:pl-[calc(15rem+2rem)] md:pr-8 lg:max-w-none xl:pr-12">
        <div className="mx-auto max-w-5xl">{children}</div>
      </main>

      {/* Mobile tab bar */}
      <nav
        aria-label="Main"
        className="leather safe-bottom fixed inset-x-0 bottom-0 z-40 border-t border-black/30 shadow-[0_-4px_16px_-6px_rgba(30,12,4,.5)] md:hidden"
      >
        <hr className="brass-rule absolute inset-x-0 top-0 !opacity-70" />
        <div className="mx-auto grid max-w-md grid-cols-5">
          {NAV.filter((n) => TABS.includes(n.to)).map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.to === '/'}
              className={({ isActive }) =>
                cx('relative flex flex-col items-center gap-0.5 pb-2 pt-2.5 text-[11px] font-medium', isActive ? 'tab-on' : 'text-leather-ink/70')
              }
            >
              <Icon name={n.icon} size={23} />
              {n.label}
              {((n.to === '/alfred' && chat.pending) || (n.to === '/schedule' && planJob)) && <span className="absolute right-[30%] top-2 h-2 w-2 animate-pulse rounded-full bg-violet" />}
            </NavLink>
          ))}
          <button
            type="button"
            onClick={() => setMoreOpen(true)}
            aria-haspopup="dialog"
            aria-expanded={moreOpen}
            className={cx('flex flex-col items-center gap-0.5 pb-2 pt-2.5 text-[11px] font-medium', moreActive ? 'tab-on' : 'text-leather-ink/70')}
          >
            <Icon name="grid" size={23} />
            More
          </button>
        </div>
      </nav>

      {moreOpen && (
        <div className="fixed inset-0 z-50 md:hidden" role="dialog" aria-modal="true" aria-label="More pages">
          <div className="animate-fade-in absolute inset-0 bg-[#1a0f08]/50" onClick={() => setMoreOpen(false)} />
          <div className="animate-sheet-up safe-bottom absolute inset-x-0 bottom-0 rounded-t-[14px] border-t-2 border-brass bg-card p-4 shadow-lift">
            <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-line-2" />
            <div className="grid grid-cols-3 gap-2 pb-2">
              {MORE.map((n) => (
                <NavLink
                  key={n.to}
                  to={n.to}
                  className={({ isActive }) =>
                    cx('flex flex-col items-center gap-1.5 rounded-lg border px-2 py-4 text-[13px] font-medium', isActive ? 'leather border-brass' : 'border-line bg-sunk text-ink-2')
                  }
                >
                  <Icon name={n.icon} size={24} />
                  {n.label}
                </NavLink>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

export { Monogram }
