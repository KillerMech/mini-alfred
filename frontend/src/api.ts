import type {
  Anchor, AnchorInput, Checkin, CheckinAction, Block, BlockInput, BlockStatus, DaySchedule, PlanRequest,
  Area, ChatReply, CheckList, Household, PersonSettings, Profile, ShareInput, Suggestions, CompleteResult, Dashboard, Goal, GoalInput, GoalStatus, Me, Message, Metric,
  MetricEntry, MetricInput, Note, NoteKind, Ok, ReportMeta, Status, Task, TaskInput,
} from './types'

export class ApiError extends Error {
  status: number
  constructor(message: string, status: number) {
    super(message)
    this.status = status
  }
}

type Listener = () => void
const unauthListeners = new Set<Listener>()
/** Subscribe to "the session expired / not logged in" events. */
export function onUnauthorized(fn: Listener): () => void {
  unauthListeners.add(fn)
  return () => unauthListeners.delete(fn)
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const init: RequestInit = { method, credentials: 'same-origin', headers: {} }
  if (body !== undefined) {
    init.headers = { 'Content-Type': 'application/json' }
    init.body = JSON.stringify(body)
  }
  let res: Response
  try {
    res = await fetch('/api' + path, init)
  } catch {
    throw new ApiError('Can’t reach Alfred — is the server running?', 0)
  }
  const text = await res.text()
  let data: unknown = null
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    // Unknown /api paths fall through to the SPA's index.html — never treat that as data.
    throw new ApiError(res.ok ? 'Unexpected response from server' : `Request failed (${res.status})`, res.status)
  }
  const err = data && typeof data === 'object' && 'error' in data ? String((data as { error: unknown }).error) : null
  if (res.status === 401 && path !== '/login') {
    unauthListeners.forEach((fn) => fn())
    throw new ApiError(err ?? 'login required', 401)
  }
  if (!res.ok || err) throw new ApiError(err ?? `Request failed (${res.status})`, res.status)
  return data as T
}

const get = <T,>(p: string) => request<T>('GET', p)
const post = <T,>(p: string, b?: unknown) => request<T>('POST', p, b ?? {})
const patch = <T,>(p: string, b: unknown) => request<T>('PATCH', p, b)
const del = <T = Ok,>(p: string) => request<T>('DELETE', p)
const qs = (o: Record<string, string | number | undefined>) => {
  const s = new URLSearchParams()
  for (const [k, v] of Object.entries(o)) if (v !== undefined && v !== '') s.set(k, String(v))
  const str = s.toString()
  return str ? '?' + str : ''
}

export const api = {
  // auth
  me: () => get<Me>('/me'),
  login: (username: string, password: string) => post<Ok & { name: string }>('/login', { username, password }),
  logout: () => post<Ok>('/logout'),

  // household: profile, per-person settings, sharing, suggestions
  household: () => get<Household>('/household'),
  updateProfile: (p: Partial<Profile>) => patch<Profile>('/me/profile', p),
  saveSettings: (s: PersonSettings) => request<PersonSettings>('PUT', '/me/settings', s),
  changePassword: (current: string, next: string) => post<Ok>('/me/password', { current, new: next }),
  telegramCode: () => post<{ code: string; expires_in_minutes: number }>('/me/telegram'),
  telegramUnlink: () => del('/me/telegram'),
  setShare: (s: ShareInput) => post<Ok>('/shares', s),
  suggestions: () => get<Suggestions>('/suggestions'),
  answerSuggestion: (id: number, accept: boolean) => post<{ message: string }>(`/suggestions/${id}`, { accept }),

  dashboard: () => get<Dashboard>('/dashboard'),
  status: () => get<Status>('/status'),

  // tasks
  tasks: (status: 'open' | 'done' | 'dropped' = 'open', q?: string) => get<Task[]>('/tasks' + qs({ status, q })),
  createTask: (input: TaskInput) => post<Task>('/tasks', input),
  updateTask: (id: number, input: TaskInput) => patch<Task>(`/tasks/${id}`, input),
  completeTask: (id: number) => post<CompleteResult>(`/tasks/${id}/complete`),
  setTaskStatus: (id: number, status: 'open' | 'done' | 'dropped') => post<Task>(`/tasks/${id}/status`, { status }),
  snoozeTask: (id: number, opts: { minutes?: number; until?: string }) => post<Task>(`/tasks/${id}/snooze`, opts),
  deleteTask: (id: number) => del(`/tasks/${id}`),

  // lists — `owner` is required for a list another member shared with me (omit for my own)
  lists: () => get<CheckList[]>('/lists'),
  addListItems: (list: string, items: string[], area?: string, owner?: number) =>
    post<{ list: string; added: string[] }>('/lists', { list, items, area, owner }),
  updateItem: (id: number, patchBody: { checked?: boolean; text?: string }, owner?: number) => patch<Ok>(`/items/${id}` + qs({ owner }), patchBody),
  deleteItem: (id: number, owner?: number) => del(`/items/${id}` + qs({ owner })),
  clearChecked: (listId: number, owner?: number) => post<Ok>(`/lists/${listId}/clear` + qs({ owner })),
  deleteList: (listId: number) => del(`/lists/${listId}`),

  // metrics
  metrics: () => get<Metric[]>('/metrics'),
  createMetric: (input: MetricInput) => post<Metric>('/metrics', input),
  updateMetric: (id: number, input: MetricInput) => patch<Metric>(`/metrics/${id}`, input),
  deleteMetric: (id: number) => del(`/metrics/${id}`),
  entries: (id: number, days?: number) => get<MetricEntry[]>(`/metrics/${id}/entries` + qs({ days })),
  logEntry: (id: number, value: number, at?: string, note?: string) =>
    post<Metric>(`/metrics/${id}/entries`, { value, at: at || undefined, note: note || undefined }),
  deleteEntry: (id: number) => del(`/entries/${id}`),

  // goals
  goals: (status: GoalStatus = 'active') => get<Goal[]>('/goals' + qs({ status })),
  createGoal: (input: GoalInput) => post<Goal>('/goals', input),
  updateGoal: (id: number, input: GoalInput) => patch<Goal>(`/goals/${id}`, input),
  deleteGoal: (id: number) => del(`/goals/${id}`),

  // notes
  notes: (kind?: NoteKind) => get<Note[]>('/notes' + qs({ kind })),
  createNote: (text: string, kind: NoteKind, area?: string) => post<Note>('/notes', { text, kind, area: area || undefined }),
  deleteNote: (id: number) => del(`/notes/${id}`),

  // areas
  areas: () => get<Area[]>('/areas'),
  createArea: (a: { name: string; icon?: string; color?: string }) => post<{ id: number }>('/areas', a),
  updateArea: (id: number, a: { name?: string; icon?: string; color?: string }) => patch<Ok>(`/areas/${id}`, a),
  deleteArea: (id: number) => del(`/areas/${id}`),

  // chat
  chatHistory: () => get<Message[]>('/chat'),
  chat: (text: string) => post<ChatReply>('/chat', { text }),

  // schedules
  /** `of` = another member's id: their calendar, read-only, if they share it with me. */
  schedule: (start: string, days = 7, of?: number) => get<DaySchedule[]>('/schedule' + qs({ start, days, of })),
  plan: (req: PlanRequest) => post<DaySchedule[]>('/schedule/plan', req),
  resetDay: (date: string) => del<DaySchedule>(`/schedule/${date}`),
  approveDay: (date: string) => post<DaySchedule>(`/schedule/${date}/approve`),
  createBlock: (input: BlockInput) => post<Block>('/blocks', input),
  updateBlock: (id: number, input: BlockInput) => patch<Block>(`/blocks/${id}`, input),
  deleteBlock: (id: number) => del(`/blocks/${id}`),
  setBlockStatus: (id: number, status: BlockStatus) =>
    post<{ block: Block; message: string | null }>(`/blocks/${id}/status`, { status }),
  anchors: () => get<Anchor[]>('/anchors'),
  createAnchor: (input: AnchorInput) => post<Anchor>('/anchors', input),
  updateAnchor: (id: number, input: AnchorInput) => patch<Anchor>(`/anchors/${id}`, input),
  deleteAnchor: (id: number) => del(`/anchors/${id}`),
  skipAnchor: (id: number, date: string) => post<Anchor>(`/anchors/${id}/skip`, { date }),
  unskipAnchor: (id: number, date: string) => del<Anchor>(`/anchors/${id}/skip/${date}`),

  // end-of-day check-in
  checkin: () => get<Checkin>('/checkin'),
  checkinAct: (taskId: number, action: CheckinAction, date?: string) =>
    post<CompleteResult>(`/checkin/${taskId}`, date ? { action, date } : { action }),

  // reports
  reports: () => get<ReportMeta[]>('/reports'),
  sendReport: (kind: 'morning' | 'evening') => post<{ subject: string }>('/reports/send', { kind }),
  reportUrl: (id: number) => `/api/reports/${id}`,
  previewUrl: (kind: 'morning' | 'evening') => `/api/reports/preview/${kind}`,
}
