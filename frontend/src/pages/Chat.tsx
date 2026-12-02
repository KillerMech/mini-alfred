import { useEffect, useRef, useState } from 'react'
import { useData, useSir } from '../state'
import { useElapsed } from '../lib/hooks'
import { ActionChips, RichText } from '../components/ActionChips'
import { ErrorNote, Skeleton, Thinking } from '../components/ui'
import { Icon } from '../components/Icon'
import { Monogram } from '../components/Layout'
import { cx } from '../lib/format'
import { fmtStamp } from '../lib/dates'

const EXAMPLES = [
  'Weighed 212 this morning',
  'Remind me to call the plumber Thursday at 2pm',
  'Mow the lawn every Saturday',
  'Add milk and eggs to groceries',
  'What’s on my plate this week?',
  'I finished the tax paperwork — log it as a win',
]

const CHANNEL: Record<string, string> = { telegram: 'Telegram', web: 'Web', cli: 'CLI' }

export default function Chat() {
  const sir = useSir()
  const { chat, today } = useData()
  const [text, setText] = useState('')
  const endRef = useRef<HTMLDivElement>(null)
  const taRef = useRef<HTMLTextAreaElement>(null)
  const elapsed = useElapsed(!!chat.pending)

  useEffect(() => { void chat.loadHistory() // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' })
  }, [chat.messages?.length, chat.pending])

  const send = async (t: string) => {
    if (!t.trim() || chat.pending) return
    setText('')
    const r = await chat.send(t)
    if (!r) setText(t) // restore on failure
    taRef.current?.focus()
  }

  const msgs = chat.messages
  return (
    <div className="animate-fade-up flex min-h-[calc(100dvh-120px)] flex-col md:min-h-[calc(100dvh-40px)]">
      <header className="mb-4 flex items-center gap-3 pt-2 md:pt-4">
        <Monogram size={42} />
        <div>
          <h1 className="text-[26px] leading-tight text-ink">Alfred</h1>
          <p className="text-[13px] text-muted">Your coach, running privately on this machine. Last 7 days of conversation.</p>
        </div>
      </header>

      <div className="flex-1">
        {!msgs && !chat.error && <div className="space-y-3"><Skeleton className="h-14 w-2/3" /><Skeleton className="ml-auto h-10 w-1/2" /><Skeleton className="h-20 w-3/4" /></div>}
        {chat.error && !chat.pending && <div className="mb-3"><ErrorNote>{chat.error}</ErrorNote></div>}

        {msgs && msgs.length === 0 && !chat.pending && (
          <div className="card mx-auto mt-4 max-w-xl px-6 py-8 text-center">
            <div className="text-3xl" aria-hidden="true">🎩</div>
            <h2 className="mt-2 text-[22px] text-ink">At your service.</h2>
            <p className="mt-1 text-[14.5px] text-muted">
              Talk to me like you would a good assistant. I’ll turn it into tasks, reminders, lists and logs.
            </p>
            <div className="mt-5 flex flex-wrap justify-center gap-2">
              {EXAMPLES.map((e) => (
                <button key={e} className="chip !min-h-[38px] text-left" onClick={() => send(e)}>“{e}”</button>
              ))}
            </div>
          </div>
        )}

        <ol className="space-y-3 pb-4" aria-live="polite">
          {msgs?.map((m) => {
            const mine = m.role === 'user'
            const actions = chat.lastActions[m.id]
            return (
              <li key={m.id} className={cx('flex flex-col', mine ? 'items-end' : 'items-start')}>
                <div
                  className={cx(
                    'max-w-[88%] rounded-[20px] px-4 py-2.5 text-[15px] leading-relaxed md:max-w-[75%]',
                    mine ? 'rounded-br-md bg-accent text-accent-ink' : 'rounded-bl-md bg-card text-ink shadow-soft',
                  )}
                >
                  <RichText text={m.content} />
                  {!mine && actions && <ActionChips actions={actions} />}
                </div>
                <div className="mt-1 flex items-center gap-1.5 px-1 text-[11px] text-muted">
                  <span>{fmtStamp(m.created_at, today)}</span>
                  {m.channel !== 'web' && (
                    <span className="rounded-full border border-line px-1.5 py-px text-[10px] font-semibold uppercase tracking-wider">
                      {CHANNEL[m.channel] ?? m.channel}
                    </span>
                  )}
                </div>
              </li>
            )
          })}
          {chat.pending && (
            <>
              <li className="flex flex-col items-end">
                <div className="max-w-[88%] rounded-[20px] rounded-br-md bg-accent px-4 py-2.5 text-[15px] text-accent-ink opacity-80 md:max-w-[75%]">
                  {chat.pending}
                </div>
              </li>
              <li className="flex items-start">
                <div className="rounded-[20px] rounded-bl-md bg-card px-4 py-3 text-[14px] shadow-soft">
                  <Thinking label={elapsed < 8 ? 'Alfred is thinking…' : elapsed < 30 ? `Thinking… ${elapsed}s` : `Still working… ${elapsed}s — the local model may be loading`} />
                </div>
              </li>
            </>
          )}
        </ol>
        <div ref={endRef} />
      </div>

      <form
        onSubmit={(e) => { e.preventDefault(); void send(text) }}
        className="sticky bottom-[calc(72px+env(safe-area-inset-bottom))] z-20 -mx-1 mt-2 md:bottom-4"
      >
        <div className="card flex items-end gap-2 !rounded-[22px] p-2 shadow-lift">
          <label htmlFor="chat-input" className="sr-only">Message Alfred</label>
          <textarea
            id="chat-input"
            ref={taRef}
            rows={1}
            className="max-h-40 min-h-[44px] flex-1 resize-none bg-transparent px-3 py-2.5 text-[16px] text-ink outline-none placeholder:text-muted"
            placeholder={chat.pending ? 'Alfred is seeing to it…' : `How may I help, ${sir}?`}
            value={text}
            onChange={(e) => {
              setText(e.target.value)
              e.target.style.height = 'auto'
              e.target.style.height = Math.min(e.target.scrollHeight, 160) + 'px'
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault()
                void send(text)
              }
            }}
          />
          <button className="btn btn-primary !h-11 !w-11 !rounded-full !p-0" disabled={!text.trim() || !!chat.pending} aria-label="Send">
            <Icon name="send" size={19} />
          </button>
        </div>
      </form>
    </div>
  )
}
