import { useMemo, useState, type RefObject } from 'react'
import { CircleAlert } from 'lucide-react'
import { skillFile, type Agent, type Change, type Review } from '../api'

export function SharedSkillLinks({ plan, agents }: { plan: Review, agents: Agent[] }) {
  const links = Object.entries(plan.sharedLinks)
  if (!links.length) return null
  return <section className="note-box mini-stack">
    <h3>Agents using shared files directly</h3>
    {links.map(([skill, ids]) => {
      const names = ids.map(id => agents.find(agent => agent.id === id)?.name ?? id)
      const removed = plan.changes.some(change => change.id === skillFile(skill) && change.after === null && !change.path.endsWith('.disabled'))
      return <p key={skill}><strong>{skill}</strong> · {names.join(', ')}
        {removed && ' will lose access to this skill.'}</p>
    })}
    <small>Saving the shared files affects these agents even if you skip their app updates. SOPs leaves the links in place.</small>
  </section>
}

export function useReplacements() {
  const [approved, setApproved] = useState<Change[]>([])
  const overwrite = useMemo(() => approved.map(file => file.id), [approved])
  const forget = (id: string) => setApproved(files => files.filter(file => file.id !== id))
  const toggle = (change: Change) => {
    if (overwrite.includes(change.id)) forget(change.id)
    else setApproved(files => [...files, change])
  }
  const verify = (changes: Change[]) => {
    for (const file of approved) {
      const next = changes.find(change => change.id === file.id && change.kind === file.kind)
      if (!next || next.path !== file.path || next.before !== file.before || next.after !== file.after || next.previous !== file.previous) {
        throw new Error('A file changed while you were reviewing it. Refresh the review and check it again.')
      }
    }
  }
  return { overwrite, toggle, forget, reset: () => setApproved([]), verify }
}

export function ReviewLink({count, issue, target}: {
  count: number, issue: boolean, target: RefObject<HTMLElement | null>
}) {
  if (!count) return null
  const label = issue ? (count === 1 ? 'issue to resolve' : 'issues to resolve')
    : (count === 1 ? 'file needs a decision' : 'files need a decision')
  return <button type="button" className="link review-link" onClick={() => {
    target.current?.focus({preventScroll:true})
    target.current?.scrollIntoView({block:'start'})
  }}>
    <CircleAlert size={16} aria-hidden="true"/><span role="status">{count} {label}</span>
  </button>
}
