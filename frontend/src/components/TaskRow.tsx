import type { Task } from '../types'
import { CheckCircle } from './ui'
import { ImportanceBar } from './Importance'
import { Icon } from './Icon'
import { cx } from '../lib/format'
import { fmtTime, relDay, daysBetween } from '../lib/dates'

export function TaskRow({ task, today, checked = false, onToggle, onOpen, showDate = true, compact = false }: {
  task: Task
  today: string
  checked?: boolean
  onToggle?: () => void
  onOpen?: () => void
  showDate?: boolean
  compact?: boolean
}) {
  const overdue = task.status === 'open' && task.kind !== 'todo' && task.due_date !== null && task.due_date < today
  const done = checked || task.status === 'done'
  return (
    <li className={cx('group flex items-start gap-3 transition-opacity duration-300', compact ? 'py-2' : 'py-2.5', checked && 'opacity-60')}>
      {onToggle ? (
        <div className="pt-0.5">
          <CheckCircle checked={done} onChange={onToggle} label={`Complete “${task.title}”`} color={task.area_color} />
        </div>
      ) : (
        <span className="mt-1.5 h-3 w-3 shrink-0 rounded-full" style={{ background: task.area_color ?? 'var(--line-2)' }} aria-hidden="true" />
      )}
      <button
        type="button"
        onClick={onOpen}
        disabled={!onOpen}
        className="min-w-0 flex-1 rounded-lg text-left disabled:cursor-default"
      >
        <div className="flex items-start gap-2">
          <div className={cx('min-w-0 flex-1 text-[15px] leading-snug text-ink', done && 'line-through decoration-muted/60')}>
            {task.priority === 1 && <span className="mr-1 text-bad" aria-label="High priority">!</span>}
            {task.title}
          </div>
          {!done && <ImportanceBar weight={task.weight} className="mt-1.5 shrink-0 opacity-80 group-hover:opacity-100" />}
        </div>
        <div className="mt-0.5 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[12.5px] text-muted">
          {task.kind === 'todo' ? (
            <>
              {task.do_date && (
                <span className={cx('inline-flex items-center gap-1', task.do_date <= today ? 'font-medium text-accent' : '')}>
                  <Icon name="calendar" size={12} />planned {relDay(task.do_date, today).toLowerCase()}
                </span>
              )}
              {task.due_date && (
                <span className={cx(task.due_date < today && 'font-medium text-bad', task.due_date === today && 'font-medium text-accent')}>
                  {task.due_date < today ? `deadline passed ${relDay(task.due_date, today).toLowerCase()}` : `by ${relDay(task.due_date, today).replace('Today', 'today').replace('Tomorrow', 'tomorrow')}`}
                </span>
              )}
            </>
          ) : (
            <>
              {showDate && task.due_date && !(task.kind === 'habit' && task.due_date === today) && (
                <span className={cx(overdue && 'font-medium text-bad')}>
                  {overdue ? overdueLabel(task.due_date, today) : task.kind === 'habit' ? `next ${relDay(task.due_date, today).toLowerCase()}` : relDay(task.due_date, today)}
                </span>
              )}
              {task.due_time && <span>{fmtTime(task.due_time)}</span>}
            </>
          )}
          {task.estimate_min ? <span className="inline-flex items-center gap-1"><Icon name="clock" size={12} />{task.estimate_min < 60 ? `${task.estimate_min}m` : `${Math.round(task.estimate_min / 6) / 10}h`}</span> : null}
          {task.recur_text && (
            <span className="inline-flex items-center gap-1"><Icon name="repeat" size={12} />{task.recur_text}</span>
          )}
          {task.streak !== null && task.streak >= 2 && <span className="font-medium text-accent">🔥 {task.streak}</span>}
          {task.remind_at && !task.reminded && !task.due_time && (
            <span className="inline-flex items-center gap-1"><Icon name="bell" size={12} />{fmtTime(task.remind_at.slice(11, 16))}</span>
          )}
          {task.area && <span>{task.area_icon} {task.area}</span>}
          {task.goal && <span className="inline-flex items-center gap-1 text-violet"><Icon name="target" size={12} />{task.goal}</span>}
          {task.notes && <span className="truncate max-w-[16rem] italic">{task.notes}</span>}
        </div>
      </button>
    </li>
  )
}

function overdueLabel(due: string, today: string) {
  const n = daysBetween(due, today)
  return n === 1 ? 'Yesterday' : `${n} days overdue`
}
