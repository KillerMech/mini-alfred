// Mirrors the Rust structs in src/store.rs, src/agent.rs and src/web.rs.

export interface Area {
  id: number
  name: string
  icon: string
  color: string
  sort: number
}

export interface Task {
  id: number
  area_id: number | null
  goal_id: number | null
  title: string
  notes: string
  due_date: string | null // YYYY-MM-DD
  due_time: string | null // HH:MM
  remind_at: string | null // YYYY-MM-DD HH:MM
  reminded: boolean
  priority: number // 1 high, 2 normal, 3 low
  recur: string | null
  recur_text: string | null
  status: 'open' | 'done' | 'dropped' | string
  created_at: string
  completed_at: string | null
  area: string | null
  area_icon: string | null
  area_color: string | null
  goal: string | null
  streak: number | null
  estimate_min: number | null
  /** Importance 0.0 (trivial) – 1.0 (vital); null = not weighted yet (Alfred weighs hourly). */
  weight: number | null
  /** habit (recurring, flexible time) · task (set date & time) · todo (backlog; due_date = deadline) */
  kind: TaskKind
  /** To-dos only: the day it's planned for. */
  do_date: string | null
}

export type TaskKind = 'habit' | 'task' | 'todo'

/** Edits: an empty string clears due_date/due_time/remind_at/recur/area; omitted = unchanged. */
export interface TaskInput {
  title?: string
  notes?: string
  area?: string
  due_date?: string
  due_time?: string
  remind_at?: string
  priority?: number
  recur?: string
  goal_id?: number // 0 clears
  estimate_min?: number // 0 clears
  weight?: number // 0–1; negative clears so Alfred re-weighs
  kind?: TaskKind
  do_date?: string // '' clears
}

export interface DoneItem {
  task_id: number
  title: string
  recur: string | null
  area: string | null
  area_icon: string | null
  done_at: string
}

export interface Agenda {
  date: string
  overdue: Task[]
  today: Task[]
  upcoming: Task[]
  someday: Task[]
  done_today: DoneItem[]
}

export interface ListItem {
  id: number
  list_id: number
  text: string
  checked: boolean
  created_at: string
  checked_at: string | null
}

export interface CheckList {
  id: number
  name: string
  area_id: number | null
  area: string | null
  area_icon: string | null
  open: number
  items: ListItem[]
  /** From GET /lists (absent on the dashboard's copy): whose list it is. */
  owner_id?: number
  owner_name?: string
  /** false = another member shared it with me; mutating calls must pass `owner`. */
  mine?: boolean
  /** Member ids I've shared it with (only meaningful when mine). */
  shared_with?: number[]
}

export interface MetricEntry {
  id: number
  metric_id: number
  value: number
  at: string
  note: string
}

export type Direction = 'up' | 'down' | 'none'

export interface Metric {
  id: number
  area_id: number | null
  area: string | null
  area_icon: string | null
  name: string
  unit: string
  direction: Direction | string
  target: number | null
  remind_time: string | null
  count: number
  latest: number | null
  latest_at: string | null
  first: number | null
  first_at: string | null
  change_total: number | null
  change_7d: number | null
  change_30d: number | null
  to_target: number | null
  pct_to_target: number | null
  logged_today: boolean
}

export interface MetricInput {
  name?: string
  unit?: string
  direction?: Direction
  target?: number
  area?: string
  remind_time?: string
}

export type GoalStatus = 'active' | 'done' | 'paused' | 'dropped'

export interface Goal {
  id: number
  area_id: number | null
  area: string | null
  area_icon: string | null
  area_color: string | null
  title: string
  why: string
  target_date: string | null
  status: GoalStatus | string
  metric_id: number | null
  metric: string | null
  metric_unit: string | null
  start_value: number | null
  target_value: number | null
  current: number | null
  progress: number | null
  pct: number | null
  days_left: number | null
  task_total: number
  task_done: number
  created_at: string
}

export interface GoalInput {
  title?: string
  area?: string
  why?: string
  target_date?: string
  status?: GoalStatus
  progress?: number
  metric?: string
  target_value?: number
}

export type NoteKind = 'note' | 'journal' | 'win'

export interface Note {
  id: number
  area_id: number | null
  area: string | null
  area_icon: string | null
  kind: NoteKind | string
  text: string
  created_at: string
}

export interface Message {
  id: number
  channel: 'telegram' | 'web' | 'cli' | string
  role: 'user' | 'assistant' | string
  content: string
  created_at: string
}

export interface ReportMeta {
  id: number
  kind: 'morning' | 'evening' | string
  subject: string
  sent: boolean
  created_at: string
}

export interface DayCount {
  date: string
  n: number
}

export interface Dashboard {
  name: string
  now: string // YYYY-MM-DD HH:MM (server-local)
  agenda: Agenda
  goals: Goal[]
  metrics: Metric[]
  habits: Task[]
  lists: CheckList[]
  completions: DayCount[]
  areas: Area[]
  wins: Note[]
  schedule: DaySchedule
}

export interface Status {
  llm: boolean
  model: string
  telegram: boolean
  email: boolean
  schedule: { morning: string; evening: string; checkin: string }
  planner: { day_start: string; day_end: string; week_day: string; ping_blocks: boolean }
  timezone: string
}

export interface Me {
  authed: boolean
  id?: number
  name?: string
  username?: string
  /** How Alfred addresses this person: "sir", "ma'am", their first name… */
  address?: string
}

// ------------------------------------------------------------------ household (src/household.rs)

export interface PlannerSettings {
  day_start: string // HH:MM
  day_end: string
  preferences: string
  week_day: string // mon..sun
  default_estimate: number
  ping_blocks: boolean
}

export interface ScheduleSettings {
  morning: string // HH:MM
  evening: string
  checkin: string
  morning_telegram: boolean
  evening_checkin: boolean
}

export interface PersonSettings {
  planner: PlannerSettings
  schedule: ScheduleSettings
}

export interface Member {
  id: number
  name: string
}

export interface Profile {
  name: string
  address: string
  email: string
}

export interface Household {
  me: Profile & { id: number; username: string; telegram_linked: boolean; settings: PersonSettings }
  /** Everyone else in the household. */
  members: Member[]
  my_lists: { id: number; name: string; shared_with: number[] }[]
  /** Member ids who can see my calendar. */
  calendar_shared_with: number[]
  calendars_shared_with_me: Member[]
}

export interface ShareInput {
  grantee: number
  kind: 'calendar' | 'list'
  ref?: number
  on: boolean
}

export interface Suggestion {
  id: number
  from_id: number
  from_name: string
  to_id: number
  to_name: string
  title: string
  notes: string
  item: { kind?: TaskKind | string; due_date?: string | null; do_date?: string | null; due_time?: string | null }
  status: 'pending' | 'accepted' | 'declined' | string
  created_at: string
  answered_at: string | null
}

export interface Suggestions {
  incoming: Suggestion[]
  outgoing: Suggestion[]
}

export interface AgentAction {
  tool: string
  ok: boolean
  summary: string
}

export interface ChatReply {
  reply: string
  actions: AgentAction[]
}

export interface CompleteResult {
  task: Task
  message: string
}

export interface Ok {
  ok: boolean
}

// ------------------------------------------------------------------ schedules (src/schedule.rs)

export type BlockKind = 'anchor' | 'task' | 'habit' | 'focus' | 'admin' | 'break' | 'meal' | 'buffer'
export type BlockStatus = 'planned' | 'done' | 'skipped'
export type DayStatus = 'none' | 'draft' | 'edited' | 'approved'

export interface Anchor {
  id: number
  area_id: number | null
  area: string | null
  area_icon: string | null
  area_color: string | null
  title: string
  days: string | null // "mon,wed,fri"
  date: string | null // one-off YYYY-MM-DD
  start: string // HH:MM
  end: string
  active: boolean
  /** Upcoming dates this commitment is off. */
  skips: string[]
}

/** days: "mon,wed,fri" | "weekdays" | "daily" | "weekends"; '' clears. date: '' clears. */
export interface AnchorInput {
  title?: string
  area?: string
  days?: string
  date?: string
  start?: string
  end?: string
  active?: boolean
}

export interface Block {
  id: number
  date: string
  start: string
  end: string
  title: string
  kind: BlockKind | string
  task_id: number | null
  anchor_id: number | null
  notes: string
  status: BlockStatus | string
  pinged: boolean
  area: string | null
  area_icon: string | null
  area_color: string | null
}

/** PATCH: changing only `start` keeps the duration. task_id 0 unlinks. */
export interface BlockInput {
  date?: string
  start?: string
  end?: string
  title?: string
  kind?: BlockKind
  task_id?: number
  notes?: string
  status?: BlockStatus
}

export interface DaySchedule {
  date: string
  weekday: string
  status: DayStatus | string
  summary: string
  generated_at: string | null
  unplaced: Task[]
  blocks: Block[]
  planned_minutes: number
}

export interface PlanRequest {
  start_date?: string
  days?: number // 1-7
  instructions?: string
  force?: boolean
}

// ------------------------------------------------------------------ end-of-day check-in

export interface Checkin {
  date: string
  time: string // HH:MM
  items: Task[] // most important first
  done_today: DoneItem[]
}

export type CheckinAction = 'done' | 'tomorrow' | 'week' | 'cancel' | 'date' | 'back'
