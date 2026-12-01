import type { AgentAction } from '../types'
import { cx } from '../lib/format'

const TOOL_ICON: Record<string, string> = {
  add_task: '➕', update_task: '✏️', complete_tasks: '✅', snooze_task: '⏰', drop_task: '🗑️', find_tasks: '🔎',
  add_list_items: '🛒', check_list_items: '☑️', log_metric: '📈', create_metric: '📊', metric_history: '📉',
  add_goal: '🎯', update_goal: '🎯', add_note: '📝', add_area: '🗂️',
}

export function ActionChips({ actions }: { actions: AgentAction[] }) {
  if (!actions.length) return null
  return (
    <ul className="mt-2 flex flex-wrap gap-1.5" aria-label="What Alfred did">
      {actions.map((a, i) => (
        <li
          key={i}
          className={cx(
            'inline-flex max-w-full items-center gap-1.5 rounded-full border px-2.5 py-1 text-[12px]',
            a.ok ? 'border-line bg-sunk text-ink-2' : 'border-bad-soft bg-bad-soft text-bad',
          )}
          title={a.tool}
        >
          <span aria-hidden="true">{a.ok ? TOOL_ICON[a.tool] ?? '⚙️' : '⚠️'}</span>
          <span className="truncate">{a.summary || a.tool}</span>
        </li>
      ))}
    </ul>
  )
}

/** Light markdown: **bold**, *italic*, `code`, and line breaks. Safe (no HTML injection). */
export function RichText({ text }: { text: string }) {
  const parts = text.split(/(\*\*[^*]+\*\*|`[^`]+`|\*[^*\n]+\*)/g)
  return (
    <span className="whitespace-pre-wrap break-words">
      {parts.map((p, i) => {
        if (p.startsWith('**') && p.endsWith('**') && p.length > 4) return <strong key={i}>{p.slice(2, -2)}</strong>
        if (p.startsWith('`') && p.endsWith('`') && p.length > 2) return <code key={i} className="rounded bg-sunk px-1 text-[0.92em]">{p.slice(1, -1)}</code>
        if (p.startsWith('*') && p.endsWith('*') && p.length > 2) return <em key={i}>{p.slice(1, -1)}</em>
        return p
      })}
    </span>
  )
}
