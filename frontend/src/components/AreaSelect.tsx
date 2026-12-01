import { useData } from '../state'

/** Area dropdown. Value is the area name ('' = none). */
export function AreaSelect({ value, onChange, noneLabel = 'No area' }: { value: string; onChange: (v: string) => void; noneLabel?: string }) {
  const { areas } = useData()
  return (
    <select className="input" value={value} onChange={(e) => onChange(e.target.value)}>
      <option value="">{noneLabel}</option>
      {areas.map((a) => (
        <option key={a.id} value={a.name}>{a.icon} {a.name}</option>
      ))}
    </select>
  )
}
