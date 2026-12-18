import { useEffect, useImperativeHandle, useRef, useState } from 'react'
import { Check, ChevronDown, Search } from 'lucide-react'
import { call, skillFile, skillOf, toggle, type Skill } from './api'
import { Alert, Dialog, Menu, Select, useAction, useLoad } from './components/Controls'
import { Diff } from './components/Diff'
import { useDesk, useEditorFocus } from './desk'
import { MarkdownEditor, type EditorHandle } from './editor/MarkdownEditor'
import { ReviewButton } from './Instructions'
import type { Draft } from './useDraft'
import './skills.css'

function scalar(token: string): string | undefined {
  if (token.startsWith('"')) {
    try {
      const value: unknown = JSON.parse(token)
      return typeof value === 'string' ? value : undefined
    } catch {
      return undefined
    }
  }
  if (/^'(?:[^']|'')*'$/.test(token)) return token.slice(1, -1).replace(/''/g, "'")
  if (/^[a-zA-Z][^\[\]{}:#\t]*$/.test(token) && !/^(true|false|null)$/i.test(token)) return token
  return undefined
}

function purposeField(text: string) {
  const block = /^(?:\uFEFF)?---[ \t]*\r?\n((?:(?!^(?:---|\.\.\.)[ \t]*\r?$)[^\r\n]*\r?\n)*)^---[ \t]*(?:\r?\n|$)/m.exec(text)
  if (!block || block.index !== 0) return null
  const prefix = block[0]
  const metadata = block[1]
  const keys = new Set<string>()
  let offset = prefix.indexOf('\n') + 1
  let purpose: { value: string, from: number, to: number } | undefined
  for (const line of metadata.match(/[^\n]*\n/g) ?? []) {
    const field = /^([a-zA-Z][\w-]*):([ \t]+)("(?:[^"\\]|\\.)*"|'(?:[^']|'')*'|[^#]*?)(?:[ \t]+#.*|[ \t]*)\r?\n$/.exec(line)
    if (field) {
      const [, key, spacing, token] = field
      const value = scalar(token)
      if (value === undefined || /[\r\n]/.test(value) || keys.has(key)) return null
      keys.add(key)
      if (key === 'description') {
        const from = offset + key.length + 1 + spacing.length
        purpose = { value, from, to: from + token.length }
      }
    } else if (!/^[ \t]*(?:#.*)?\r?\n$/.test(line)) {
      return null
    }
    offset += line.length
  }
  return purpose && prefix.endsWith('\n') ? { ...purpose, prefix } : null
}

function assetName(id: string) {
  return id.split('/').slice(3).join('/')
}

type SkillCopy = Skill['copies'][number]

function copyConflict(copy: SkillCopy) {
  return copy.status === 'Local copy' || copy.status === 'Linked or unavailable' ||
    copy.status === 'Changed outside SOPs' || copy.status === 'Missing SKILL.md'
}

function localConflict(skill: Skill) {
  return skill.shared && skill.copies.some(copyConflict)
}

function copyLabel(copy: SkillCopy | undefined, selected: boolean) {
  if (copy && copyConflict(copy)) return copy.status
  if (copy?.status === 'Managed copy') return selected ? 'Available now' : 'Available until the copy is removed'
  return selected ? 'Available after you apply the change' : 'No copy'
}

function availability(skill: Skill) {
  if (skill.removed) return 'Skill settings'
  const count = skill.availableApps.length
  if (!count) return skill.apps.length ? 'Review agent links' : 'Choose agents'
  return count === 1 ? 'Available to 1 agent' : `Available to ${count} agents`
}

function skillStatus(skill: Skill) {
  if (skill.removed) return 'Removal drafted'
  if (localConflict(skill)) return 'Local conflict'
  if (skill.edited) return 'Edited'
  if (!skill.shared) return 'Local only'
  return undefined
}

function useSkills() {
  const { revision, draft, setup } = useDesk()
  return useLoad(() => call('skills'), [revision, setup.drafts, setup.linkDrafts, draft.doc?.version])
}

export function Skills() {
  const { draft, source, show, setup } = useDesk()
  const inventory = useSkills()
  const navigation = useAction()
  const [query, setQuery] = useState('')
  const [local, setLocal] = useState<{ id: string, from?: string }>()
  const initialized = useRef(false)
  const id = local && local.from === draft.doc?.id ? local.id : skillOf(draft.doc?.id ?? '')
  const chosen = inventory.data?.find(skill => skill.id === id)
  const doc = draft.doc && chosen?.shared && skillOf(draft.doc.id) === chosen.id ? draft.doc : undefined
  const search = query.trim().toLowerCase()
  const matches = inventory.data?.filter(skill =>
    [skill.name, skill.id, skill.description].some(value => value.toLowerCase().includes(search))) ?? []

  useEffect(() => {
    if (initialized.current || !inventory.data) return
    initialized.current = true
    if (id) return
    const first = inventory.data.find(skill => skill.shared && !skill.removed)
    if (first) navigation.act(() => source(skillFile(first.id)))
  }, [id, inventory.data, navigation, source])

  function openSkill(skill: Skill) {
    navigation.act(async () => {
      if (skill.shared) {
        if (draft.doc?.id !== skillFile(skill.id) || local) await source(skillFile(skill.id))
        setLocal(undefined)
      } else {
        await draft.save()
        setLocal({ id: skill.id, from: draft.doc?.id })
      }
    })
  }

  return <main className="workspace skills-workspace">
    <aside className="skills-library" aria-label="Skill library">
      <div className="row between skills-library-head">
        <h2>Your skills</h2>
        {!setup.readOnly && <Menu label="Add" className="skills-add">
          <button onClick={() => show({ type: 'newSkill' })}>Create or import a skill</button>
        </Menu>}
      </div>
      <label className="skills-search">
        <Search size={17} aria-hidden="true"/>
        <span className="sr">Find a skill</span>
        <input type="search" value={query} onChange={event => setQuery(event.target.value)} placeholder="Find a skill"/>
      </label>
      <div className="skills-list">
        {inventory.error && <div className="stack skills-list-message">
          <Alert>{inventory.error}</Alert>
          <button className="button" onClick={inventory.refresh}>Try again</button>
        </div>}
        {!inventory.data && inventory.busy && <p className="skills-list-message" role="status">Loading skills…</p>}
        {inventory.data && matches.length === 0 && <p className="muted skills-list-message" role="status">
          {search ? 'No skills match your search.' : 'No skills in this library yet.'}
        </p>}
        {matches.map(skill => <button key={skill.id} className="skills-item" disabled={navigation.busy}
          aria-current={chosen?.id === skill.id ? 'true' : undefined} onClick={() => openSkill(skill)}>
          <span className="skills-item-title"><strong>{skill.name}</strong><small>{skillStatus(skill)}</small></span>
          {skill.description && <small>{skill.description}</small>}
        </button>)}
      </div>
    </aside>
    <section className="editor-pane skills-main" aria-label="Skill details">
      <header className="doc-head">
        <div className="doc-title">
          <h1>{chosen?.name ?? 'Skills'} {doc && !chosen?.removed && <code>{assetName(doc.id)}</code>}</h1>
          {chosen?.shared && <p className="muted">Linked agents use this workflow separately from shared instructions.</p>}
        </div>
        <div className="doc-buttons">
          {chosen?.shared && <button className="button quiet" onClick={() => show({ type: 'skillSettings' })}>
            {availability(chosen)}
            <ChevronDown size={14} aria-hidden="true"/>
          </button>}
          <ReviewButton/>
        </div>
      </header>
      {navigation.error && <Alert>{navigation.error}</Alert>}
      {chosen?.shared && !chosen.removed && chosen.files.length > 1 && <div className="skills-files row wrap">
        <nav className="row wrap" aria-label="Skill files">
          {chosen.files.map(file => <button className="button quiet" key={file}
            aria-current={doc?.id === file ? 'page' : undefined} disabled={navigation.busy}
            onClick={() => navigation.act(async () => { if (file !== doc?.id) await source(file) })}>
            {assetName(file)}
          </button>)}
        </nav>
        {!setup.readOnly && <button className="link" onClick={() => show({ type: 'skillSettings' })}>Manage files</button>}
      </div>}
      {chosen?.removed ? <div className="skills-empty"><h2>Removal drafted</h2>
        <p>Review the removal before applying it, or undo it in Skill settings.</p>
      </div> : doc && (doc.draft || doc.disk !== null) ? <SkillEditor key={doc.id} doc={doc}/> : chosen && !chosen.shared ?
        <div className="skills-empty"><h2>Local locations</h2><Locations skill={chosen}/></div> :
        inventory.data?.length === 0 && !setup.readOnly ? <div className="skills-empty first-skill">
          <h2>Create your first skill</h2>
          <p>Give an agent a repeatable task, like reviewing a pull request. You choose which apps can use it. Your shared instructions stay the same.</p>
          <div><button className="button primary" onClick={() => show({ type: 'newSkill' })}>Create or import a skill</button></div>
        </div> : <div className="skills-empty" role="status">
          {inventory.busy ? 'Loading skill…' : chosen ? 'This file is no longer available.' : 'Select a skill to open it.'}
        </div>}
    </section>
  </main>
}

function SkillEditor({ doc }: { doc: Draft }) {
  const { draft, setup, editor } = useDesk()
  const bodyEditor = useRef<EditorHandle>(null)
  const purpose = useRef<HTMLInputElement>(null)
  const text = useRef(doc.text)
  text.current = doc.text
  const main = doc.id === skillFile(skillOf(doc.id) ?? '')
  const [mask] = useState(() => main && purposeField(doc.text) !== null)
  const field = mask ? purposeField(doc.text) : null
  const prefix = field?.prefix ?? ''
  const prefixLines = prefix.split('\n').length - 1
  const value = doc.text.slice(prefix.length)
  const base = doc.base ?? ''
  const baseField = field ? purposeField(base) : null
  const readOnly = Boolean(setup.readOnly || doc.deleted)

  useImperativeHandle(editor, () => ({
    focus: () => bodyEditor.current?.focus(),
    find: () => bodyEditor.current?.find(),
    reveal: line => line <= prefixLines ? purpose.current?.focus() : bodyEditor.current?.reveal(line - prefixLines),
    selection: () => {
      const selected = bodyEditor.current?.selection() ?? { from: 0, to: 0, text: '' }
      return { ...selected, from: selected.from + prefix.length, to: selected.to + prefix.length }
    },
    replaceSelection: replacement => bodyEditor.current?.replaceSelection(replacement),
  }), [prefix.length, prefixLines])
  useEditorFocus(doc.id)

  function update(next: string) {
    text.current = next
    draft.change(next)
  }

  return <div className="source-content skills-source">
    {field ? <label className="skills-purpose">
      <span>When to use this skill</span>
      <input ref={purpose} value={field.value} readOnly={readOnly} onChange={event => {
        const current = purposeField(text.current)
        const description = event.target.value
        if (current && description !== current.value) {
          const quoted = JSON.stringify(description).replace(/[\u0085\u2028\u2029]/g, char =>
            '\\u' + char.charCodeAt(0).toString(16).padStart(4, '0'))
          update(text.current.slice(0, current.from) + quoted + text.current.slice(current.to))
        }
      }}/>
    </label> : main && <p className="skills-source-note muted">Editing the complete SKILL.md, including its metadata.</p>}
    <MarkdownEditor ref={bodyEditor} docId={setup.root + '/' + doc.id + (field ? '#body' : '')}
      ariaLabel={assetName(doc.id)} value={value} base={base.slice(baseField?.prefix.length ?? 0)}
      onChange={next => update((field ? purposeField(text.current)?.prefix ?? prefix : '') + next)}
      readOnly={readOnly}/>
  </div>
}

function CompareCopy({skill, path}: {skill: Skill, path:string}) {
  const [file,setFile] = useState('SKILL.md')
  const {data,error,busy} = useLoad(()=>call('compareSkill',{id:skill.id,path,file}),[skill.id,path,file])
  return <div className="mini-stack">
    {error && <Alert>{error}</Alert>}
    {data && data.files.length > 1 && <Select label="Inspect a skill file" value={file} onChange={setFile}>
      {data.files.map(name=><option value={name} key={name}>{name}</option>)}
    </Select>}
    {busy ? <small role="status">Opening file…</small> : data && !error && (skill.shared ? <>
      <small>Comparing the local file (−) with the shared version (+). Neither file will change.</small>
      <Diff before={data.local} after={data.shared}/>
    </> : <pre className="file-view">{data.local}</pre>)}
  </div>
}

function Locations({ skill }: { skill: Skill }) {
  const [open,setOpen] = useState('')
  return <div className="stack skills-locations">
    {localConflict(skill) && <Alert>Some locations have a different copy or a link SOPs can’t verify. Check them below before linking this skill.</Alert>}
    {skill.shared && <div className="mini-stack"><strong>Shared skill folder</strong><code>{skill.path}</code></div>}
    {skill.copies.map(copy => <div className="mini-stack" key={copy.location + copy.path}>
      <strong>{copy.location}</strong><code>{copy.path}</code><small>{copy.status}</small>
      {['Managed copy','Local copy','Local only','Changed outside SOPs'].includes(copy.status) && <>
        <div><button className="link" aria-expanded={open === copy.path} onClick={()=>setOpen(open===copy.path ? '' : copy.path)}>
          {open===copy.path ? 'Close files' : skill.shared ? 'Compare files' : 'Read files'}
        </button></div>
        {open===copy.path && <CompareCopy skill={skill} path={copy.path}/>}
      </>}
    </div>)}
  </div>
}

export function SkillPanel() {
  const { panel } = useDesk()
  return panel?.type === 'newSkill' ? <NewSkill/> : <SkillSettings/>
}

function NewSkill() {
  const { draft, reload, show, source } = useDesk()
  const { act, busy, error } = useAction()
  const [folder, setFolder] = useState('')
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const close = () => { if (!busy) show(undefined) }

  return <Dialog title="Add a skill" close={close} error={error} actions={<>
    <button className="button" onClick={close} disabled={busy}>Cancel</button>
    <button className="button primary" form="new-skill" type="submit" disabled={busy || !name.trim()}>
      {folder ? 'Import as draft' : 'Create draft'}
    </button>
  </>}>
    <form id="new-skill" className="stack" onSubmit={event => {
      event.preventDefault()
      act(async () => {
        await draft.save()
        const id = await call('createSkill', { name: name.trim(), description, folder: folder || undefined })
        await source(skillFile(id))
        await reload()
      })
    }}>
      <div className="row wrap">
        <button className="button" type="button" disabled={busy} onClick={() => act(async () => {
          const picked = await call('pick', { kind: 'folder' })
          if (!picked) return
          setFolder(picked)
          if (!name.trim()) setName(picked.split(/[\\/]/).filter(Boolean).at(-1) ?? '')
        })}>Choose a folder to import</button>
        {folder && <button type="button" className="link" disabled={busy} onClick={() => setFolder('')}>Start with a blank skill</button>}
      </div>
      {folder && <p className="path">{folder}</p>}
      <label className="field">Skill name<input data-focus required value={name} disabled={busy} onChange={event => setName(event.target.value)}/></label>
      {!folder && <label className="field">When to use this skill<input value={description} disabled={busy}
        onChange={event => setDescription(event.target.value)}/></label>}
    </form>
  </Dialog>
}

function SkillSettings() {
  const { draft, setup, show } = useDesk()
  const inventory = useSkills()
  const id = skillOf(draft.doc?.id ?? '')
  const skill = inventory.data?.find(item => item.id === id)
  const close = () => show(undefined)
  if (skill) return <EditSkill key={skill.id} skill={skill}/>
  return <Dialog title="Skill settings" close={close} error={inventory.error}>
    {inventory.busy ? <p role="status">Loading skill…</p> : <p>This skill is no longer available.</p>}
    {inventory.error && <button className="button" onClick={inventory.refresh}>Try again</button>}
    {setup.readOnly && <p className="muted">{setup.readOnly}</p>}
  </Dialog>
}

function renamedId(name: string) {
  const id = name.replace(/[A-Z]/g, letter => letter.toLowerCase()).match(/[a-z0-9]+/g)?.join('-') ?? ''
  return id && id.length <= 100 && !/^(aux|con|prn|nul|com[0-9]|lpt[0-9])$/.test(id) ? id : 'local'
}

function EditSkill({ skill }: { skill: Skill }) {
  const { draft, reload, setup, show, source, notify } = useDesk()
  const { act, busy, error } = useAction()
  const shared = skill.copies.filter(copy => copy.status === 'Shared link')
  const direct = new Set(shared.map(copy => copy.app))
  const managed = skill.apps.filter(id => !direct.has(id))
  const [links, setLinks] = useState(managed)
  const [rename, setRename] = useState('')
  const [file, setFile] = useState('')
  const [confirm, setConfirm] = useState<'remove' | 'undo' | 'file'>()
  const close = () => { if (!busy) show(undefined) }
  const readOnly = Boolean(setup.readOnly)
  const changed = links.length !== skill.apps.length || links.some(id => !skill.apps.includes(id))
  const main = skillFile(skill.id)
  const apps = setup.agents.filter(app => !direct.has(app.id) &&
    ((app.enabled && app.skills) || managed.includes(app.id) || skill.availableApps.includes(app.id)))

  function modify(work: () => Promise<void>) {
    act(async () => {
      await draft.save()
      await work()
      await reload()
      show(undefined)
    })
  }

  function addFile() {
    const name = file.trim()
    const id = main.slice(0, -'SKILL.md'.length) + name
    modify(async () => {
      if (name.toLowerCase() === 'skill.md' || skill.files.some(path => path.toLowerCase() === id.toLowerCase())) {
        throw new Error('Choose a new file path.')
      }
      const existing = await call('document', { id })
      if (existing.draft || existing.disk !== null) throw new Error('Choose a new file path.')
      await call('save',{edits:[{id,version:existing.version,text:''}]})
      await source(id)
      notify('File added to the private draft.')
    })
  }

  return <Dialog title={skill.name} close={close} error={error} actions={<>
    <button className="button" onClick={close} disabled={busy}>Close</button>
    {!readOnly && !skill.removed && (apps.length > 0 || changed) && <button className="button primary" disabled={busy || !changed}
      onClick={() => modify(async () => {
        await call('linkSkill', { id: skill.id, apps: links })
        notify('Links saved to the private draft.')
      })}>Save link draft</button>}
  </>}>
    {shared.length > 0 && <section className="note-box mini-stack">
      <h3>Already linked</h3>
      <ul className="skills-linked-agents">
        {shared.map(copy => <li key={copy.app}><Check size={16} aria-hidden="true"/>{copy.location}</li>)}
      </ul>
      <p>Applying changes updates the shared files for everyone listed here. SOPs leaves existing links in place.</p>
    </section>}
    {managed.length !== skill.apps.length && <p className="hint">Save the link draft to clear duplicate selections. Existing links will stay in place.</p>}
    {!skill.removed && (apps.length > 0 || !shared.length) && <fieldset className="skills-link-options" disabled={busy || readOnly}>
      <legend>Copies managed by SOPs</legend>
      {apps.length ? apps.map(app => {
        const copy = skill.copies.find(item => item.app === app.id)
        const selected = links.includes(app.id)
        const blocked = copy && copyConflict(copy)
        return <label key={app.id} className="check">
          <input type="checkbox" checked={selected} disabled={!selected && (!app.enabled || !app.skills || blocked)}
            onChange={() => setLinks(current => toggle(current, app.id))}/>
          <span><strong>{app.name}</strong><small>{copyLabel(copy, selected)}</small></span>
        </label>
      }) : <p className="muted">Connect an app with a skills folder to link this skill.</p>}
    </fieldset>}
    <details open={localConflict(skill)}><summary>File locations</summary><Locations skill={skill}/></details>
    {!readOnly && !skill.removed && <>
      <form className="row wrap skills-panel-form" onSubmit={event => { event.preventDefault(); addFile() }}>
        <label className="field grow">New text file path<input required disabled={busy} value={file}
          onChange={event => setFile(event.target.value)}/></label>
        <button className="button" disabled={busy || !file.trim()}>Add file</button>
      </form>
      {draft.doc && draft.doc.id !== main && <div className="stack">
        <button className="link danger" onClick={() => setConfirm('file')}>Remove {assetName(draft.doc.id)}…</button>
        {confirm === 'file' && <div className="note-box stack">
          <p>Remove this file from the skill? You can review the affected copies before applying.</p>
          <button className="button danger" disabled={busy} onClick={() => modify(async () => {
            const doc = draft.doc
            if (!doc || doc.id === main || skillOf(doc.id) !== skill.id) throw new Error('Choose a supporting file first.')
            await call('save',{edits:[{id:doc.id,version:doc.version,text:null}]})
            await source(main)
            notify('Removed the file from the draft.')
          })}>Remove file from draft</button>
        </div>}
      </div>}
      <form className="row wrap skills-panel-form" onSubmit={event => {
        event.preventDefault()
        modify(async () => {
          const name = rename.trim()
          await call('changeSkill', { id: skill.id, rename: name })
          await source(skillFile(renamedId(name)))
          notify('Rename saved to the private draft.')
        })
      }}>
        <label className="field grow">New skill name<input required disabled={busy} value={rename}
          onChange={event => setRename(event.target.value)}/></label>
        {rename.trim() && shared.length > 0 && <p className="hint">Renaming this skill will break the existing links. SOPs can’t move links managed elsewhere.</p>}
        <button className="button" disabled={busy || !rename.trim()}>Draft rename</button>
      </form>
    </>}
    {!readOnly && <div className="stack">
      <div className="row wrap">
        {!skill.removed && <button className="button danger" disabled={busy} onClick={() => setConfirm('remove')}>Remove skill</button>}
        {skill.edited && <button className="button" disabled={busy} onClick={() => setConfirm('undo')}>{skill.renameOrigin ? 'Undo rename' : 'Undo private edits'}</button>}
      </div>
      {confirm === 'remove' && <div className="mini-stack">
        <p>{managed.length ? 'Review will include removing links to ' + managed.map(id =>
          setup.agents.find(app => app.id === id)?.name ?? id).join(', ') + '.' : 'Review will include removing the shared skill and its files.'}</p>
        {shared.length > 0 && <p>The agents listed under Already linked will lose access to this skill. Their links will stay in place.</p>}
        <button className="button danger" disabled={busy} onClick={() => modify(async () => {
          await call('changeSkill', { id: skill.id })
          await source(main)
          notify('Removal saved to the private draft.')
        })}>Draft removal</button>
      </div>}
      {confirm === 'undo' && <div className="mini-stack">
        {skill.renameOrigin ? <p>Restore the name <strong>{skill.renameOrigin}</strong> and the drafts you had before renaming? Later edits will be discarded.</p> : <p>Discard all private file and link changes for <strong>{skill.name}</strong>?</p>}
        <button className="button danger" disabled={busy} onClick={() => modify(async () => {
          await call('undoSkill', { id: skill.id })
          await source(skill.renameOrigin ? skillFile(skill.renameOrigin) : main)
          notify(skill.renameOrigin ? 'Restored the original skill.' : 'Private edits discarded for this skill.')
        })}>Discard private edits</button>
      </div>}
    </div>}
  </Dialog>
}
