import { invoke } from '@tauri-apps/api/core'

export const shared = 'shared/core.md'
export const policy = 'shared/coding-memory/instructions.md'

export type Agent = {
  id: string
  name: string
  output: string
  skills: string | null
  enabled: boolean
  createDirs: boolean
  builtin: boolean
}

export type AppStatus = Agent & {
  installed: boolean
  exists: boolean
  managed: boolean
  verified: boolean
  at: number | null
  revision: string | null
  problem: string | null
}

export type CloudConnection = {
  origin: string
  workspace: string
  device: string
  pending: boolean
  applied: number | null
  skillReporting: boolean
  withdrawingSkillReport: boolean
}

export type CloudDevice = { device: string, name: string, owner: boolean }
export type Invitation = { id: string, expires: number, recovery: boolean }
export type CloudStatus = Omit<CloudConnection, 'pending' | 'skillReporting' | 'withdrawingSkillReport'> & {
  owner: boolean
  skills: boolean
  head: number
  devices: CloudDevice[]
  invites: Invitation[]
}
export type InvitationReview = { origin: string, path: string | null, proof: string }
export type CloudVersion = { version: number, device: string, created: number }
export type Publication = { token: string, parent: number, recipients: CloudDevice[], before: Edition | null, after: Edition, published: number | null, automatic: boolean, targets: string[] }
export type SyncPreferences = {enabled: boolean, ready: boolean, queued: boolean, files: string[], targets: string[]}
export type SyncReport = {state: 'off' | 'setup' | 'current' | 'published' | 'received' | 'review', head: number, message: string}

export type Setup = {
  cloud: CloudConnection | null
  sync: SyncPreferences | null
  name: string
  host: string
  root: string
  hosts: string[]
  external: boolean
  agents: AppStatus[]
  readOnly: string | null
  policy: boolean
  drafts: string[]
  linkDrafts: string[]
  lastMove: {id:string, from:string, to:string} | null
  pendingPush: string | null
  lastRevision: string | null
}

export type Computer = {
  id: string
  name: string
  status: string
  sending: boolean
  files: string[]
  expected: string
  verified: string | null
  checked: number | null
  lastContact: number
  incoming: boolean
}

export type Summary = {
  platform: string
  system: string
  suggestion: string
  setup: Setup | null
  computers: Computer[]
}

export type Inspection = {
  returning: boolean
  setup: Pick<Setup, 'host' | 'root' | 'name' | 'readOnly' | 'external'> & { agents: Record<string, Agent> }
  hosts: string[]
  existing: string[]
  shared: string
  fingerprint: string
}

export type Source = {
  id: string
  text: string
  base: string | null
  disk: string | null
  version: string
  draft: boolean
  conflict: boolean
  binary: boolean
  deleted: boolean
}

export type Edit = { id: string, version: string, text: string | null, resolve?: boolean }
export type Section = { source: string, text: string, apps: string[] }
export type RuleHint = { repeated:boolean, first:Hit, second:Hit }
export type Preview = { sections: Section[], text: string, hints: RuleHint[] }
export type Hit = { id: string, text: string, line: number }
export type Action = 'apply' | 'restore'
export type SkillAction = { mode: 'switch', id: string, enabled: boolean } |
  { mode: 'save', id: string, apps: string[], expected: string[] }
export type Options = { action: Action, targets: string[], overwrite: string[], receipt?: string, copiesFor?: string, skill?: SkillAction }
export type Change = {
  kind: 'source' | 'output' | 'skill'
  id: string
  path: string
  before: string | null
  after: string | null
  previous: string | null
  needsApproval: boolean
}
export type LinkChange = { skill: string, before: string[], after: string[] }

export type Review = {
  token: string
  autoShare: string[]
  options: Options
  changes: Change[]
  links: LinkChange[]
  sharedLinks: Record<string, string[]>
  hints: Record<string, RuleHint[]>
  retained: string[]
  blocked: string[]
  outputs: Record<string, string>
  revision: string
}
export type Receipt = {
  id: string
  at: number
  action: Action | 'publish' | 'update'
  revision: string
  paths: string[]
  links: LinkChange[]
  result: string
  commit?: string
  complete: boolean
}
export type Skill = {
  id: string
  name: string
  description: string
  path: string
  files: string[]
  apps: string[]
  appliedApps: string[]
  availableApps: string[]
  saved: boolean
  disabled: boolean
  edited: boolean
  renameOrigin: string | null
  removed: boolean
  copies: {
    app: string | null
    location: string
    path: string
    status: 'Shared link' | 'Linked or unavailable' | 'Missing SKILL.md' | 'Managed copy' |
      'Changed outside SOPs' | 'Local copy' | 'Local only' | 'Planned' | 'Missing'
  }[]
  shared: boolean
}

export type Placement = 'linked' | 'managed' | 'absent' | 'conflict' | 'readOnly'
export type SkillComputer = {
  device: string
  name: string
  updated: number | null
  version: number | null
  stale: boolean
  agents: {id: string, name: string, skills: Record<string, Placement>}[]
}
export type SkillChange = {target:string, version:number, skill:string, app:string, add:boolean}
export type SkillRequest = SkillChange & {
  id:string
  sender:string
  created:number
  decision:'pending' | 'reviewed' | 'declined'
  proof:string
}
export type SkillActivity = {
  device:string
  head:number
  reporting:boolean
  ready:boolean
  supported:boolean
  computers:SkillComputer[]
  requests:SkillRequest[]
}
export type RequestReview = {token:string, targetName:string, appName:string, sent:string | null}
export type SkillDecision = 'draft' | 'decline' | 'cancel'
export type Activity = {
  code: string | null
  seconds: number
  requestId: string | null
  requester: string | null
  error: string | null
  computers: Computer[]
}
export type Edition = { name: string, revision: string, files: Record<string, string> }
export type Incoming = {
  review: { name: string, files: Record<string, string>, apps: AppStatus[], plan: Review, conflicts: string[], drafts: Record<string, string | null> }
  receipt: Receipt | null
}
export type Snapshot = { at: number, name: string, apps: Record<string, Record<string, string>> }
export type Diagnostics = {
  current: Snapshot
  snapshots: Snapshot[]
  encryption: boolean
  hasKeyFile: boolean
  hasSops: boolean
  hasCli: boolean
  data: string
  version: string
}

type Id = { id: string }
export type PromptItem = Id & { title: string, text: string, pinned: boolean, trashed: boolean }
export type PromptEdit = { id: string | null, title: string, text: string }
export type PromptLibrary = { version: string, items: PromptItem[], draft: PromptEdit | null }
export type PromptApp = 't3Code' | 'claudeCode' | 'chatGpt' | 'claude'
export type PromptChange =
  | { kind: 'checkpoint', edit: PromptEdit | null }
  | { kind: 'save', edit: PromptEdit }
  | { kind: 'pin', id: string, pinned: boolean }
  | { kind: 'trash' | 'restore' | 'delete', id: string }

type Commands = {
  summary: [void, Summary]
  pick: [{ kind: 'file' | 'folder' | 'destination' }, string | null]
  inspect: [{ root?: string, name: string, host?: string }, Inspection]
  start: [{ name: string, host?: string, root?: string, confirmation?: string, switchFrom?: string }, Summary]
  draftDocuments: [void, Source[]]
  document: [Id, Source]
  save: [{ edits: Edit[] }, Source[]]
  movePassage: [{ from:string, version:string, to:string, start:number, passage:string }, void]
  undoMove: [Id, void]
  discard: [Id & { version: string }, void]
  search: [{ query: string, filter: { agent?: string, host?: string, scope: string } }, Hit[]]
  preview: [{ agent: string, host: string }, Preview]
  review: [{ options: Options }, Review]
  apply: [{ options: Options, token: string }, Receipt]
  history: [void, Receipt[]]
  backup: [Id, Change[]]
  setAgent: [{ agent: Agent }, void]
  removeAgent: [Id, void]
  prompts: [void, PromptLibrary]
  changePrompt: [{ version: string, change: PromptChange }, PromptLibrary]
  findPrompts: [{ query: string }, Pick<PromptItem, 'id' | 'title'>[]]
  promptApps: [void, PromptApp[]]
  openPrompt: [Id & { version: string, target: PromptApp, details: string }, void]
  skills: [void, Skill[]]
  compareSkill: [Id & { path:string, file:string }, { files:string[], local:string|null, shared:string|null }]
  linkSkill: [Id & { apps: string[], expected: string[] }, void]
  importGithub: [{ url: string, skill?: string, name?: string }, {id: string} | {folders: string[]}]
  createSkill: [{ name: string, description: string, folder?: string }, string]
  changeSkill: [Id & { rename?: string }, void]
  undoSkill: [Id, void]
  diagnostics: [{ capture: boolean }, Diagnostics]
  export: [{ text: string }, string | null]
  exportTemplate: [void, string | null]
  cloudInspect: [{ code?: string }, InvitationReview | null]
  cloudJoin: [{ name: string, proof: string, code?: string, path: string | null }, CloudConnection]
  cloudStatus: [void, CloudStatus]
  cloudAutomatic: [{device: string, enabled: boolean}, SyncPreferences]
  cloudSync: [{device: string}, SyncReport]
  skillActivity: [{device: string, report: boolean}, SkillActivity]
  skillReporting: [{device: string, enabled: boolean}, void]
  requestSkill: [{device: string, change: SkillChange, token?: string}, RequestReview]
  resolveSkillRequest: [{device: string, id: string, decision: SkillDecision, proof:string}, void]
  cloudInvite: [{ recovery: boolean }, {invite: Invitation, path: string} | null]
  cloudRevoke: [Id & { invitation: boolean }, void]
  cloudLeave: [{ forget: boolean }, void]
  cloudHistory: [{ before?: number }, CloudVersion[]]
  cloudVersion: [{ version: number }, Edition]
  cloudChoices: [void, string[]]
  cloudPublish: [{ selected: string[], restore?: number, token?: string }, Publication]
  cloudReceive: [{ version: number, targets: string[], overwrite: string[], token?: string }, Incoming]
  nearby: [void, Activity]
  invite: [void, Activity]
  cancel: [void, void]
  join: [{ code: string, name: string }, string]
  shareChoices: [void, string[]]
  offer: [{ selected: string[] }, Edition]
  approve: [{ requestId: string, selected: string[], revision: string }, void]
  incoming: [Id & { targets: string[], overwrite: string[], token?: string }, Incoming]
  refresh: [Id, void]
  nextEdition: [Id, Edition]
  publish: [Id & { revision: string }, void]
  disconnect: [Id, void]
}

const pendingChanges = new Set<Promise<unknown>>()
const writes = new Set<keyof Commands>([
  'start', 'save', 'movePassage', 'undoMove', 'discard', 'apply', 'setAgent', 'removeAgent',
  'cloudJoin', 'cloudInvite', 'cloudRevoke', 'cloudLeave', 'cloudPublish', 'cloudReceive', 'cloudAutomatic', 'cloudSync',
  'linkSkill', 'importGithub', 'createSkill', 'changeSkill', 'undoSkill', 'incoming', 'approve', 'publish', 'disconnect',
  'skillReporting', 'requestSkill', 'resolveSkillRequest', 'changePrompt',
])

export async function finishChanges() {
  while (pendingChanges.size) await Promise.all([...pendingChanges])
}

export function call<K extends keyof Commands>(
  op: K, ...args: Commands[K][0] extends void ? [] : [Commands[K][0]]
): Promise<Commands[K][1]> {
  const request = invoke<Commands[K][1]>('run', { request: { op, ...args[0] } })
  if (!writes.has(op)) return request
  const pending = op === 'cloudSync' ? request.catch(() => undefined) : request
  pendingChanges.add(pending)
  return request.finally(() => pendingChanges.delete(pending))
}

export function toggle(items: string[], item: string) {
  return items.includes(item) ? items.filter(v => v !== item) : [...items, item]
}

export function date(unix: number | null) {
  return unix ? new Date(unix * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'No check yet'
}

export function problem(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}

export const skillFile = (id: string) => 'shared/skills/' + id + '/SKILL.md'
export const skillOf = (id: string) => id.startsWith('shared/skills/') ? id.split('/')[2] : null
