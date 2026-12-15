import { diffLines } from 'diff'
import { useMemo } from 'react'
import type { Change } from '../api'

export function Diff({before,after}: {before:string|null,after:string|null}) {
  const parts = useMemo(() => diffLines(before ?? '', after ?? '', {maxEditLength:3500}), [before,after])
  if (before === after) return <p className="muted">No text changes</p>
  if (!parts) return <div className="stack"><details><summary>Previous file</summary>
    <pre className="file-view">{before}</pre></details><details open><summary>Proposed file</summary>
    <pre className="file-view">{after}</pre></details></div>
  return <div className="diff" tabIndex={0} aria-label="File changes">
    {parts.map((part,i) => <pre key={i} className={part.added ? 'added' : part.removed ? 'removed' : ''}>
      <span aria-label={part.added ? 'Added' : part.removed ? 'Removed' : 'Unchanged'}>{part.added ? '+' : part.removed ? '−' : ' '}</span>
      <span>{part.value.replace(/\r?\n$/,'') || ' '}</span>
    </pre>)}
  </div>
}

export function FileChange({change, expanded = false}: {change:Change, expanded?:boolean}) {
  const verb = change.after === null ? 'Remove' : change.before === null ? 'Create' : 'Update'
  return <details open={expanded}>
    <summary>{verb} <code>{change.kind === 'source' ? change.id : change.path}</code></summary>
    <Diff before={change.before} after={change.after}/>
  </details>
}
