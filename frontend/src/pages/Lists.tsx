import { useState } from 'react'
import { api } from '../api'
import type { CheckList, ListItem, Member } from '../types'
import { useAct, useData, useToast } from '../state'
import { useLoad } from '../lib/hooks'
import { Card, CheckCircle, ConfirmButton, Empty, ErrorNote, Field, PageHeader, Skeleton } from '../components/ui'
import { AreaSelect } from '../components/AreaSelect'
import { Icon } from '../components/Icon'
import { cx, plural } from '../lib/format'

const splitItems = (s: string) => s.split(/[,\n]/).map((x) => x.trim()).filter(Boolean)
/** Lists from different members can share ids, so key them by owner too. */
const listKey = (l: CheckList) => `${l.owner_id ?? 0}:${l.id}`
/** The `owner` to send for a list someone else shared with me (undefined for my own). */
const ownerOf = (l: CheckList) => (l.mine === false ? l.owner_id : undefined)
type PatchItem = (id: number, fn: (i: ListItem) => ListItem | null) => void

export default function Lists() {
  const { version } = useData()
  const { data, setData, error, loading, reload } = useLoad(() => api.lists(), [version])
  const { data: hh } = useLoad(() => api.household(), [version])
  const [creating, setCreating] = useState(false)
  const members = hh?.members ?? []

  // Optimistic local update of a single item, within one list (item ids are only unique per owner).
  const patchItem = (key: string): PatchItem => (id, fn) =>
    setData((ls) =>
      ls?.map((l) => {
        if (listKey(l) !== key) return l
        const items = l.items.map((i) => (i.id === id ? fn(i) : i)).filter((i): i is ListItem => i !== null)
        return { ...l, items, open: items.filter((i) => !i.checked).length }
      }) ?? null,
    )
  const setShared = (key: string, shared: number[]) =>
    setData((ls) => ls?.map((l) => (listKey(l) === key ? { ...l, shared_with: shared } : l)) ?? null)

  return (
    <div className="animate-fade-up">
      <PageHeader
        eyebrow="Groceries, packing, someday"
        title="Lists"
        action={<button className="btn btn-primary" onClick={() => setCreating(true)}><Icon name="plus" size={18} />New list</button>}
      />
      {creating && <NewList onDone={() => setCreating(false)} />}
      {error && <ErrorNote onRetry={reload}>{error}</ErrorNote>}
      {!data && loading && <div className="grid gap-4 md:grid-cols-2"><Skeleton className="h-64" /><Skeleton className="h-64" /></div>}
      {data && data.length === 0 && !creating && (
        <Card className="p-4">
          <Empty icon="🛒" title="No lists yet">
            Start one here, or tell Alfred “Add milk and eggs to groceries”.
          </Empty>
        </Card>
      )}
      <div className="grid items-start gap-4 md:grid-cols-2">
        {data?.map((l) => (
          <ListCard key={listKey(l)} list={l} members={members} patchItem={patchItem(listKey(l))} setShared={(ids) => setShared(listKey(l), ids)} />
        ))}
      </div>
    </div>
  )
}

function NewList({ onDone }: { onDone: () => void }) {
  const act = useAct()
  const [name, setName] = useState('')
  const [items, setItems] = useState('')
  const [area, setArea] = useState('')
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    const its = splitItems(items)
    if (!name.trim() || !its.length) return
    const r = await act(() => api.addListItems(name.trim(), its, area || undefined), (x) => `Created “${x.list}” with ${plural(x.added.length, 'item')}`)
    if (r) onDone()
  }
  return (
    <Card className="animate-fade-up mb-5 p-5">
      <form onSubmit={submit} className="space-y-3">
        <div className="grid gap-3 sm:grid-cols-[1fr_12rem]">
          <Field label="List name"><input className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="Costco, Packing for Maine…" autoFocus /></Field>
          <Field label="Area"><AreaSelect value={area} onChange={setArea} /></Field>
        </div>
        <Field label="First items" hint="Separate with commas to add several at once.">
          <input className="input" value={items} onChange={(e) => setItems(e.target.value)} placeholder="Milk, eggs, coffee" />
        </Field>
        <div className="flex justify-end gap-2">
          <button type="button" className="btn" onClick={onDone}>Cancel</button>
          <button className="btn btn-primary" disabled={!name.trim() || !splitItems(items).length}>Create list</button>
        </div>
      </form>
    </Card>
  )
}

function ListCard({ list, members, patchItem, setShared }: { list: CheckList; members: Member[]; patchItem: PatchItem; setShared: (ids: number[]) => void }) {
  const act = useAct()
  const toast = useToast()
  const { bump } = useData()
  const [add, setAdd] = useState('')
  const [showChecked, setShowChecked] = useState(false)
  const [sharing, setSharing] = useState(false)
  const owner = ownerOf(list)
  const shared = list.shared_with ?? []
  const sharedNames = members.filter((m) => shared.includes(m.id)).map((m) => m.name)

  const share = async (m: Member, on: boolean) => {
    const before = shared
    setShared(on ? [...shared, m.id] : shared.filter((x) => x !== m.id))
    try {
      await api.setShare({ grantee: m.id, kind: 'list', ref: list.id, on })
      toast(on ? `${m.name} can now see and add to “${list.name}”.` : `“${list.name}” is no longer shared with ${m.name}.`, 'good')
    } catch (e) {
      setShared(before)
      toast(e instanceof Error ? e.message : String(e), 'bad')
    }
  }
  const open = list.items.filter((i) => !i.checked)
  const checked = list.items.filter((i) => i.checked)

  const addItems = async (e: React.FormEvent) => {
    e.preventDefault()
    const its = splitItems(add)
    if (!its.length) return
    const r = await act(() => api.addListItems(list.name, its, undefined, owner))
    if (r) {
      setAdd('')
      if (r.added.length < its.length) toast(`${plural(its.length - r.added.length, 'item')} already on the list`, 'info')
    }
  }

  const toggle = async (i: ListItem) => {
    patchItem(i.id, (x) => ({ ...x, checked: !x.checked }))
    try {
      await api.updateItem(i.id, { checked: !i.checked }, owner)
      bump()
    } catch (e) {
      patchItem(i.id, (x) => ({ ...x, checked: i.checked }))
      toast(e instanceof Error ? e.message : String(e), 'bad')
    }
  }

  return (
    <article className="card p-5">
      <div className="mb-2 flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            {list.area && list.mine !== false && <span className="label">{list.area_icon} {list.area}</span>}
            {list.mine === false && (
              <span className="inline-flex items-center gap-1 rounded-full border border-brass/40 bg-sunk px-2 py-0.5 text-[11.5px] font-semibold text-ink-2">
                {list.owner_name}’s · shared
              </span>
            )}
          </div>
          <h2 className="text-[21px] text-ink">{list.name}</h2>
          <p className="text-[12.5px] text-muted">
            {open.length ? `${plural(open.length, 'item')} to get` : 'All done ✨'}
            {list.mine !== false && sharedNames.length > 0 && <> · shared with {sharedNames.join(', ')}</>}
          </p>
        </div>
        {list.mine !== false && (
          <div className="flex shrink-0 items-center">
            {members.length > 0 && (
              <button className={cx('icon-btn', sharing && '!bg-sunk !text-ink')} aria-expanded={sharing} aria-label={`Share ${list.name}`} title="Share" onClick={() => setSharing(!sharing)}>
                <Icon name="people" size={17} />
              </button>
            )}
            <ConfirmButton className="icon-btn" label={`Delete list ${list.name}`} confirmText="Delete list?" onConfirm={() => act(() => api.deleteList(list.id), `Deleted “${list.name}”`)}>
              <Icon name="trash" size={18} />
            </ConfirmButton>
          </div>
        )}
      </div>

      {sharing && list.mine !== false && (
        <div className="animate-fade-up mb-3 flex flex-wrap items-center gap-1.5 rounded-xl bg-sunk px-3 py-2">
          <span className="mr-1 text-[13px] text-muted">Share with</span>
          {members.map((m) => {
            const on = shared.includes(m.id)
            return (
              <button key={m.id} type="button" className="chip !min-h-[30px] text-[13px]" aria-pressed={on} onClick={() => share(m, !on)}>
                {on && <Icon name="check" size={13} />}{m.name}
              </button>
            )
          })}
        </div>
      )}

      <form onSubmit={addItems} className="mb-2 flex gap-2">
        <label className="sr-only" htmlFor={`add-${list.id}`}>Add items to {list.name}</label>
        <input id={`add-${list.id}`} className="input" value={add} onChange={(e) => setAdd(e.target.value)} placeholder="Add items, comma separated" enterKeyHint="done" />
        <button className="btn btn-primary !px-3" disabled={!add.trim()} aria-label="Add"><Icon name="plus" size={18} /></button>
      </form>

      <ul className="divide-y divide-line">
        {open.map((i) => <Item key={i.id} item={i} owner={owner} onToggle={() => toggle(i)} patchItem={patchItem} />)}
      </ul>

      {checked.length > 0 && (
        <div className="mt-2 border-t border-line pt-2">
          <div className="flex items-center justify-between">
            <button className="inline-flex items-center gap-1 text-[13px] font-medium text-muted hover:text-ink" aria-expanded={showChecked} onClick={() => setShowChecked(!showChecked)}>
              <Icon name="chevron" size={14} className={cx('transition-transform', showChecked && 'rotate-90')} />
              {checked.length} checked
            </button>
            <button className="btn btn-sm btn-ghost" onClick={() => act(() => api.clearChecked(list.id, owner), 'Cleared checked items')}>Clear checked</button>
          </div>
          {showChecked && (
            <ul className="mt-1 divide-y divide-line">
              {checked.map((i) => <Item key={i.id} item={i} owner={owner} onToggle={() => toggle(i)} patchItem={patchItem} />)}
            </ul>
          )}
        </div>
      )}
    </article>
  )
}

function Item({ item, owner, onToggle, patchItem }: { item: ListItem; owner?: number; onToggle: () => void; patchItem: PatchItem }) {
  const toast = useToast()
  const { bump } = useData()
  const [editing, setEditing] = useState(false)
  const [text, setText] = useState(item.text)

  const save = async () => {
    setEditing(false)
    const t = text.trim()
    if (!t || t === item.text) { setText(item.text); return }
    patchItem(item.id, (x) => ({ ...x, text: t }))
    try { await api.updateItem(item.id, { text: t }, owner); bump() } catch (e) { toast(e instanceof Error ? e.message : String(e), 'bad') }
  }
  const remove = async () => {
    patchItem(item.id, () => null)
    try { await api.deleteItem(item.id, owner); bump() } catch (e) { toast(e instanceof Error ? e.message : String(e), 'bad'); bump() }
  }

  return (
    <li className="group flex items-center gap-3 py-2">
      <CheckCircle checked={item.checked} onChange={onToggle} label={`${item.checked ? 'Uncheck' : 'Check'} ${item.text}`} size={24} />
      {editing ? (
        <input
          className="input !min-h-[34px] !py-1"
          value={text}
          autoFocus
          aria-label="Edit item"
          onChange={(e) => setText(e.target.value)}
          onBlur={save}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void save()
            if (e.key === 'Escape') { setText(item.text); setEditing(false) }
          }}
        />
      ) : (
        <button
          className={cx('min-w-0 flex-1 truncate rounded text-left text-[15px]', item.checked ? 'text-muted line-through' : 'text-ink')}
          onClick={() => { setText(item.text); setEditing(true) }}
          aria-label={`Edit ${item.text}`}
        >
          {item.text}
        </button>
      )}
      <button className="icon-btn !h-8 !w-8 shrink-0 opacity-50 group-hover:opacity-100 focus:opacity-100" aria-label={`Delete ${item.text}`} onClick={remove}>
        <Icon name="x" size={15} />
      </button>
    </li>
  )
}
