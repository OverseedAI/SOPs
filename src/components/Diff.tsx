import { diffLines } from 'diff'
import { useMemo, useState } from 'react'
import type { Change } from '../api'

function Unchanged({text, first, last}: {text:string, first:boolean, last:boolean}) {
  const lines = text.split(/\r?\n/)
  const from = first ? 0 : 2
  const to = lines.length - (last ? 0 : 2)
  const context = (value:string) => <pre><span aria-label="Unchanged"> </span><span>{value || ' '}</span></pre>
  if (to - from < 4) return context(text)
  return <>
    {!first && context(lines.slice(0,from).join('\n'))}
    <details className="unchanged">
      <summary>{to - from} unchanged lines</summary>
      {context(lines.slice(from,to).join('\n'))}
    </details>
    {!last && context(lines.slice(to).join('\n'))}
  </>
}

export function Diff({before,after}: {before:string|null,after:string|null}) {
  const parts = useMemo(() => diffLines(before ?? '', after ?? '', {maxEditLength:3500}), [before,after])
  if (before === after) return <p className="muted">No text changes</p>
  if (!parts) return <div className="stack"><details><summary>Previous file</summary>
    <pre className="file-view">{before}</pre></details><details open><summary>Proposed file</summary>
    <pre className="file-view">{after}</pre></details></div>
  return <div className="diff" tabIndex={0} aria-label="File changes">
    {parts.map((part,i) => {
      const text = part.value.replace(/\r?\n$/,'')
      if (!part.added && !part.removed) return <Unchanged key={i} text={text} first={i===0} last={i===parts.length-1}/>
      return <pre key={i} className={part.added ? 'added' : 'removed'}>
        <span aria-label={part.added ? 'Added' : 'Removed'}>{part.added ? '+' : '−'}</span>
        <span>{text || ' '}</span>
      </pre>
    })}
  </div>
}

export function FileChange({change, expanded = false}: {change:Change, expanded?:boolean}) {
  const verb = change.after === null ? 'Remove' : change.before === null ? 'Create' : 'Update'
  const [open, setOpen] = useState(expanded)
  return <details open={open} onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>{verb} <code>{change.kind === 'source' ? change.id : change.path}</code></summary>
    {open && <Diff before={change.before} after={change.after}/>}
  </details>
}
