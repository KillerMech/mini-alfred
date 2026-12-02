import { useState } from 'react'
import { api } from '../api'
import type { ReportMeta } from '../types'
import { useAct, useData, useSir } from '../state'
import { useElapsed, useLoad } from '../lib/hooks'
import { Card, Empty, ErrorNote, PageHeader, Skeleton, Spinner, Thinking } from '../components/ui'
import { Icon } from '../components/Icon'
import { fmtStamp } from '../lib/dates'
import { cx } from '../lib/format'

type View = { kind: 'report'; r: ReportMeta } | { kind: 'preview'; which: 'morning' | 'evening' } | null

export default function Reports() {
  const sir = useSir()
  const { version, today } = useData()
  const act = useAct()
  const { data, error, loading, reload } = useLoad(() => api.reports(), [version])
  const [view, setView] = useState<View>(null)
  const [frameLoading, setFrameLoading] = useState(false)
  const [sending, setSending] = useState<'morning' | 'evening' | null>(null)
  const elapsed = useElapsed(frameLoading && view?.kind === 'preview')

  const open = (v: View) => {
    setView(v)
    setFrameLoading(true)
  }
  const send = async (kind: 'morning' | 'evening') => {
    setSending(kind)
    await act(() => api.sendReport(kind), (r) => `📬 Sent: ${r.subject}`)
    setSending(null)
  }
  const src = view?.kind === 'report' ? api.reportUrl(view.r.id) : view?.kind === 'preview' ? api.previewUrl(view.which) : null

  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="Daily briefings"
        title="Reports"
        subtitle={`The morning briefing and evening wrap-up I send you, ${sir}.`}
      />
      <div className="mb-6 grid gap-3 sm:grid-cols-2">
        <Card className="p-4">
          <div className="label flex items-center gap-1.5"><Icon name="sun" size={14} className="text-accent" />Morning briefing</div>
          <div className="mt-3 flex flex-wrap gap-2">
            <button className="btn btn-sm" onClick={() => open({ kind: 'preview', which: 'morning' })}><Icon name="eye" size={15} />Preview</button>
            <button className="btn btn-sm btn-primary" disabled={!!sending} onClick={() => send('morning')}>
              {sending === 'morning' ? <Spinner size={14} /> : <Icon name="mail" size={15} />}Send now
            </button>
          </div>
        </Card>
        <Card className="p-4">
          <div className="label flex items-center gap-1.5"><Icon name="moon" size={14} className="text-violet" />Evening wrap-up</div>
          <div className="mt-3 flex flex-wrap gap-2">
            <button className="btn btn-sm" onClick={() => open({ kind: 'preview', which: 'evening' })}><Icon name="eye" size={15} />Preview</button>
            <button className="btn btn-sm btn-violet" disabled={!!sending} onClick={() => send('evening')}>
              {sending === 'evening' ? <Spinner size={14} /> : <Icon name="mail" size={15} />}Send now
            </button>
          </div>
        </Card>
      </div>
      {sending && <p className="-mt-3 mb-5 text-[13px] text-muted"><Thinking label="Alfred is writing your briefing and sending it — this can take a minute." /></p>}

      <div className={cx('grid gap-5', view && 'lg:grid-cols-[minmax(260px,340px)_1fr]')}>
        <Card className={cx('p-2', view && 'hidden lg:block')}>
          <div className="label px-3 pb-1 pt-3">Archive</div>
          {error && <div className="p-3"><ErrorNote onRetry={reload}>{error}</ErrorNote></div>}
          {!data && loading && <div className="space-y-2 p-3"><Skeleton className="h-12" /><Skeleton className="h-12" /></div>}
          {data && data.length === 0 && <Empty icon="📬" title="No reports yet">Your first briefing will appear here after it’s sent.</Empty>}
          <ul>
            {data?.map((r) => {
              const active = view?.kind === 'report' && view.r.id === r.id
              return (
                <li key={r.id}>
                  <button
                    onClick={() => open({ kind: 'report', r })}
                    aria-current={active}
                    className={cx('flex w-full items-start gap-3 rounded-xl px-3 py-2.5 text-left transition-colors', active ? 'bg-accent-soft' : 'hover:bg-sunk')}
                  >
                    <span aria-hidden="true" className="mt-0.5">{r.kind === 'evening' ? '🌙' : '☀️'}</span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[14.5px] font-medium text-ink">{r.subject}</span>
                      <span className="text-[12px] text-muted">{fmtStamp(r.created_at, today)} · {r.kind}</span>
                    </span>
                    <span className={cx('mt-0.5 text-[12px] font-semibold', r.sent ? 'text-good' : 'text-bad')} title={r.sent ? 'Emailed' : 'Not sent'}>
                      {r.sent ? '✓ sent' : '✗ not sent'}
                    </span>
                  </button>
                </li>
              )
            })}
          </ul>
        </Card>

        {view && src && (
          <Card className="flex min-h-[70dvh] flex-col overflow-hidden">
            <div className="flex items-center gap-2 border-b border-line px-4 py-2.5">
              <button className="icon-btn -ml-2 lg:hidden" onClick={() => setView(null)} aria-label="Back to archive"><Icon name="chevron" className="rotate-180" /></button>
              <div className="min-w-0 flex-1 truncate text-[14px] font-medium text-ink">
                {view.kind === 'report' ? view.r.subject : `Preview · ${view.which} briefing`}
              </div>
              <a className="icon-btn" href={src} target="_blank" rel="noreferrer" aria-label="Open in new tab"><Icon name="send" size={17} className="-rotate-45" /></a>
              <button className="icon-btn hidden lg:inline-flex" onClick={() => setView(null)} aria-label="Close viewer"><Icon name="x" size={18} /></button>
            </div>
            <div className="relative flex-1 bg-paper">
              {frameLoading && (
                <div className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-2 bg-paper/80 text-center text-[14px]">
                  {view.kind === 'preview' ? (
                    <>
                      <Thinking label={`Alfred is drafting the ${view.which} briefing… ${elapsed}s`} />
                      <span className="max-w-xs text-[12.5px] text-muted">The local model writes the coaching notes — this usually takes under a minute.</span>
                    </>
                  ) : <Spinner />}
                </div>
              )}
              <iframe
                key={src}
                src={src}
                title={view.kind === 'report' ? view.r.subject : 'Report preview'}
                className="absolute inset-0 h-full w-full border-0 bg-white"
                sandbox="allow-same-origin allow-popups allow-popups-to-escape-sandbox"
                onLoad={() => setFrameLoading(false)}
              />
            </div>
          </Card>
        )}
      </div>
    </div>
  )
}
