import type { Agent, Change, Review } from './api'

export type SkillFileChange = { name: string, change: Change }
export type Destination = { name: string, files: SkillFileChange[] }
export type Bundle = { skill: string, destinations: Map<string, Destination> }

function skillLocation(change: Change, agents: Agent[]) {
  if (change.kind === 'output') return
  const app = change.kind === 'skill' ? agents.find(agent => agent.id === change.id) : undefined
  const folder = change.kind === 'source' ? 'shared/skills' : app?.skills
  if (!folder) return
  const root = folder.replaceAll('\\', '/').replace(/\/+$/, '') + '/'
  const path = change.kind === 'source' ? change.id : change.path.replaceAll('\\', '/')
  if (!path.startsWith(root)) return
  const [skill, ...parts] = path.slice(root.length).split('/')
  if (!skill || !parts.length) return
  const name = parts.join('/')
  const inactive = name === 'SKILL.md' && change.path?.replaceAll('\\', '/').endsWith('/SKILL.md.disabled')
  return { skill, name: inactive ? 'SKILL.md.disabled' : name, app }
}

export function groupReviewFiles(files: Change[], agents: Agent[]) {
  const bundles = new Map<string, Bundle>()
  const other: Change[] = []
  for (const change of files) {
    const found = skillLocation(change, agents)
    if (!found) {
      other.push(change)
      continue
    }
    const { skill, name, app } = found
    const bundle = bundles.get(skill) ?? { skill, destinations: new Map<string, Destination>() }
    bundles.set(skill, bundle)
    const key = app?.id ?? ''
    const destination = bundle.destinations.get(key) ?? { name: app ? app.name + ' copy' : 'Shared library', files: [] }
    const file = { name, change }
    if (name === 'SKILL.md') destination.files.unshift(file)
    else destination.files.push(file)
    bundle.destinations.set(key, destination)
  }
  return { bundles: [...bundles.values()], other }
}

export function libraryOnly(plan: Review) {
  return plan.options.action === 'apply' && !plan.links.length && !plan.retained.length &&
    !Object.keys(plan.sharedLinks).length && !plan.autoShare.length && plan.changes.length > 0 &&
    plan.changes.every(change => change.kind === 'source' && change.id.startsWith('shared/skills/') &&
      change.after !== null)
}
