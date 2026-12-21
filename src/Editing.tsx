import { useEffect, useState } from 'react'
import { ArrowRight, Search } from 'lucide-react'
import { call, policy, shared, skillOf } from './api'
import { useDesk } from './desk'
import { sourceTitle, audience } from './Instructions'
import { Alert, Dialog, Select, useAction, useLoad } from './components/Controls'
import { Diff } from './components/Diff'

export function SearchPanel() {
  const {show,source,draft,info,setup,openPrompt} = useDesk()
  const [query,setQuery] = useState('')
  const [input, setInput] = useState('')
  const [agent,setAgent] = useState('')
  const [host,setHost] = useState('')
  const [scope,setScope] = useState('all')
  const {act,error:actionError} = useAction()
  useEffect(() => {
    const timer = window.setTimeout(()=>setQuery(input.trim()),120)
    return () => window.clearTimeout(timer)
  },[input])
  const {data,error,busy} = useLoad(async () => {
    if (!query) return
    await draft.save()
    const includePrompts = scope === 'prompts' || (scope === 'all' && !agent && !host)
    const [files,prompts] = await Promise.all([
      scope === 'prompts' ? [] : call('search',{query,filter:{agent:agent || undefined,host:host || undefined,scope}}),
      includePrompts ? call('findPrompts',{query}).catch(() => null) : [],
    ])
    return {files,prompts}
  },[query,agent,host,scope])
  const searching = busy || input.trim() !== query
  const count = (data?.files.length ?? 0) + (data?.prompts?.length ?? 0)
  return <Dialog title="Search SOPs" close={() => show()} error={error || actionError}>
    <label className="search-field">
      <Search size={17}/>
      <input aria-label="Search instructions, skills and prompts" data-focus maxLength={400} value={input} placeholder="Search instructions, skills and prompts"
        onChange={e=>setInput(e.target.value)}/>
    </label>
    <details>
      <summary>Filter results{(agent || host || scope !== 'all') && ' · Filters on'}</summary>
      <div className="row wrap">
        <Select label="Filter by app" value={agent} onChange={setAgent} disabled={scope === 'prompts'}>
          <option value="">All apps</option>{setup.agents.map(a=><option key={a.id} value={a.id}>{a.name}</option>)}
        </Select>
        <Select label="Filter by computer" value={host} onChange={setHost} disabled={scope === 'prompts'}>
          <option value="">All computers</option>{setup.hosts.map(h=><option key={h} value={h}>{h === setup.host ? 'This '+ info.platform : h}</option>)}
        </Select>
        <Select label="Filter by scope" value={scope} onChange={next => {
          if (next === 'prompts') { setAgent(''); setHost('') }
          setScope(next)
        }}>
          <option value="all">All sources</option><option value="shared">Shared instructions</option>
          <option value="additions">Additions</option><option value="skills">Skills</option>
          <option value="prompts">Prompts</option>
        </Select>
      </div>
      <p className="hint">App and computer filters include inherited instructions and local skill links. Saved prompts have no app or computer assignments.</p>
    </details>
    {query && !searching && data?.prompts === null && <Alert>Couldn’t search your prompts. Open Prompts to try again.</Alert>}
    {query && !searching && data?.prompts && !count && <p role="status" className="muted">No matches. Try another phrase or change the filters.</p>}
    {!query && <p className="muted">Find a sentence or title and open it.</p>}
    {query && !searching && !!count && <p className="hint" role="status">{data?.files.length === 80 || data?.prompts?.length === 80 ? 'Showing the first matches' : count + (count === 1 ? ' match' : ' matches')}</p>}
    {!searching && !!count && <div className="boxed">
      {data?.prompts?.map(hit=><button key={hit.id} className="item" onClick={() => openPrompt(hit.id)}>
        <span><strong>{hit.title}</strong><small>Prompt</small></span><ArrowRight size={16}/>
      </button>)}
      {data?.files.map(hit=>
      <button key={hit.id+'-'+hit.line} className="item" onClick={() => act(() => source(hit.id,hit.line))}>
        <span><strong>{sourceTitle(hit.id,setup,info.platform)}</strong> · Line {hit.line}
          <small>{hit.text}</small></span><ArrowRight size={16}/>
      </button>)}</div>}
  </Dialog>
}

export function Audience() {
  const {setup,info,draft,show,source,task} = useDesk()
  const id = draft.doc?.id ?? shared
  const rows = setup.agents.filter(a=>a.enabled)
  const {data,error} = useLoad(async () => Promise.all(rows.map(async a => {
    const result = await call('preview',{agent:a.id,host:setup.host})
    return { ...a, included: result.sections.some(s => s.source===id) }
  })),[id])
  return <Dialog title="Who gets this document?" close={() => show()} error={error}
    intro={audience(id,setup,info.platform)}
    actions={<><button className="link" onClick={() => show({type:'agents'})}>Choose apps</button>
      <button className="button" onClick={()=>show()}>Done</button></>}>
    <p>Each connected app reads its matching instructions together in one file. This list shows what happens on this computer.</p>
    <div className="boxed">{data?.map(a=><div className="item" key={a.id}>
      <div><strong>{a.name}</strong><small>{a.included ? 'Included when you apply' : 'Skips this source'}</small></div>
      <button className="link" onClick={()=>task(()=>source('hosts/'+setup.host+'/'+a.id+'.md'))}>Edit just for {a.name}</button>
    </div>)}</div>
    <p className="note-box">Adding a more specific instruction leaves the original in place. Edit the original to replace it.</p>
    {setup.policy && <button className="link" onClick={() => task(()=>source(policy))}>Read the memory policy</button>}
  </Dialog>
}

function append(text:string,note:string,quick:boolean) {
  const line = text.includes('\r\n') ? '\r\n' : '\n'
  const separator = text.endsWith('\n') || !text ? '' : line
  if (!quick) return text + separator + note + (note.endsWith('\n') ? '' : line)
  const heading = /^## Quick notes[ \t]*\r?$/m.exec(text)
  const entry = '- ' + note.trim().replace(/\r?\n/g,line+'  ') + line
  if (!heading) return text + separator + (text ? line : '') + '## Quick notes' + line + line + entry
  const start = heading.index + heading[0].length
  const sectionEnd = text.slice(start).search(/\n#{1,2}\s/)
  if (sectionEnd < 0) return text + separator + entry
  const index = start + sectionEnd + 1
  return text.slice(0,index) + entry + line + text.slice(index)
}

export function Capture({moving}: {moving: boolean}) {
  const {editor,draft,show,setup,info,agent,host,source,notify,reload} = useDesk()
  const current = draft.doc
  const [selection] = useState(() => moving ? editor.current?.selection() : undefined)
  const [note,setNote] = useState(selection?.text ?? '')
  const choices = [shared, 'agents/'+agent+'/extra.md','hosts/'+host+'/host.md','hosts/'+host+'/'+agent+'.md']
    .filter(id => !moving || id !== current?.id)
  const [id,setId] = useState(moving ? '' : current && choices.includes(current.id) ? current.id : choices[0])
  const {act,busy,error} = useAction()
  const add = () => act(async () => {
    await draft.save()
    if (moving) {
      if (!current || !selection) throw new Error('Select a passage first.')
      const original = await call('document',{id:current.id})
      if (!selection.text || original.text !== current.text || original.text.slice(selection.from,selection.to) !== selection.text)
        throw new Error('The selection changed. Select the text again.')
      const start = new TextEncoder().encode(original.text.slice(0,selection.from)).length
      await call('movePassage',{from:original.id,version:original.version,to:id,start,passage:selection.text})
    } else {
      const dest = await call('document',{id})
      if (dest.text.split(/\r?\n/).some(line=>line === note || line === '- '+note)) throw new Error('This note is already in that file.')
      await call('save',{edits:[{id,version:dest.version,text:append(dest.text,note,id===shared)}]})
    }
    await reload()
    await source(id)
    notify(moving ? 'Moved in draft. Undo the move in Private edits.' : 'Saved as a private draft. Review before applying.')
  })
  const ready = note.trim().length > 0
  return <Dialog title={moving ? 'Move selected instructions' : 'Add a quick note'} close={()=>show()} error={error}
    actions={<><button className="button" onClick={()=>show()}>Cancel</button>
      <button className="button primary" disabled={!id || !ready || busy} onClick={add}>{moving ? 'Move in draft' : 'Add to draft'}</button></>}>
    {moving && !ready && <Alert>Select the passage in your instructions first.</Alert>}
    <label className="field">{moving ? 'Selected text' : 'Instruction'}
      <textarea data-focus rows={4} value={note} readOnly={moving} placeholder="Run tests before pushing." onChange={e=>setNote(e.target.value)}/>
    </label>
    <label className="field">Save to
      <Select label="Save to" value={id} onChange={setId}>
        {moving && <option value="" disabled>Choose a destination</option>}{choices.map(value=>
        <option key={value} value={value}>{sourceTitle(value,setup,info.platform)}</option>)}</Select>
    </label>
    {id && <div className="note-box"><strong>{audience(id,setup,info.platform)}</strong>
      <p><code>{id}</code>{id === shared && !moving && ' · Quick notes'}</p>
      {moving && <p>Review both the removal and the addition together.</p>}</div>}
  </Dialog>
}

export function Conflict() {
  const {draft,show,notify,reload} = useDesk()
  const doc = draft.doc!
  const external = doc.external ?? doc
  const current = doc.external ? doc.external.text : doc.disk ?? ''
  const [text,setText] = useState(doc.text)
  const {act,error,busy} = useAction()
  if (doc.binary) return <Dialog title="Compare bundled assets" close={()=>show()} error={error}
    actions={<><button className="button" onClick={()=>show()}>Back</button>
      <button className="button primary" disabled={busy} onClick={()=>act(async () => {
        await call('discard', {id:doc.id, version:external.version})
        await draft.refresh()
        await reload()
        show()
        notify('Kept the file on disk and discarded this asset’s draft.')
      })}>Keep file on disk</button></>}>
    <code>{doc.id}</code>
    <p>The file on disk changed. Keeping it discards the pending change to this asset.</p>
    <Diff before={current} after={doc.deleted ? null : doc.text}/>
  </Dialog>
  const resolve = () => act(async () => {
    const [saved] = await call('save',{edits:[{id:doc.id, text, version:external.version,resolve:true}]})
    draft.replace(saved)
    await reload()
    show()
    notify('Saved the resolved draft. The original file is unchanged.')
  })
  return <Dialog title="Compare both versions" close={()=>show()} wide error={error}
    intro="The original stays on disk until you review and apply your draft."
    actions={<><button className="button" onClick={()=>show()}>Back</button>
      <button className="button primary" disabled={busy} onClick={resolve}>Save resolved draft</button></>}>
    <code>{doc.id}</code>
    <details><summary>Show common starting point</summary><pre className="file-view">{doc.base || 'New document'}</pre></details>
    <h3>What changed outside this editor</h3><Diff before={doc.base} after={current}/>
    <label className="field">Your draft<textarea rows={9} value={text} onChange={e=>setText(e.target.value)}/></label>
    <div className="row wrap">
      <button className="link" onClick={()=>setText(current)}>Use the other version</button>
      <button className="link" onClick={()=>setText(doc.text)}>Return to my draft</button>
      <button className="link" onClick={()=>act(async () => {
        const file = await call('export',{text:doc.text})
        if(file) notify('Exported a private copy.')
      })}>Export my draft…</button>
    </div>
  </Dialog>
}

function DraftComparison({before, after}: {before:string|null, after:string|null}) {
  const [open, setOpen] = useState(false)
  return <details onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Compare changes</summary>
    {open && <Diff before={before} after={after}/>}
  </details>
}

export function Drafts() {
  const {draft,setup,info,show,reload,source,review,notify} = useDesk()
  const move = setup.lastMove
  const [discard,setDiscard] = useState('')
  const {data,error,busy,refresh} = useLoad(() => call('draftDocuments'), [setup.drafts.join('|')])
  const action = useAction()
  return <Dialog title="Private edits" close={()=>show()} error={action.error || error}
    intro="These drafts stay on this computer until you apply or publish them."
    actions={<><button className="button" onClick={()=>show()}>Done</button>
      <button className="button primary" onClick={()=>review()}>Review changes</button></>}>
    {!busy && !setup.drafts.length && !setup.linkDrafts.length && <p>No private edits.</p>}
    {move && <div className="note-box row between wrap">
      <span className="grow">Moved from {sourceTitle(move.from,setup,info.platform)} to {sourceTitle(move.to,setup,info.platform)}</span>
      <button className="button" disabled={action.busy} onClick={()=>action.act(async () => {
        await draft.save()
        await call('undoMove',{id:move.id})
        await reload()
        await source(move.from)
        notify('Restored both documents to how they were before the move.')
      })}>Undo move</button>
    </div>}
    {data?.map(doc=><div className="stack" key={doc.id}>
      <div className="row between wrap">
        <div className="grow"><h3>{sourceTitle(doc.id,setup,info.platform)}</h3><code>{doc.id}</code></div>
        {(!doc.deleted || doc.conflict) && <button className="link" onClick={()=>action.act(()=>source(doc.id))}>Open</button>}
        {move?.from !== doc.id && move?.to !== doc.id &&
          <button className="link danger" onClick={()=>setDiscard(discard === doc.id ? '' : doc.id)}>Discard…</button>}
      </div>
      {data.length > 10 ? <DraftComparison before={doc.base} after={doc.deleted ? null : doc.text}/> :
        <Diff before={doc.base} after={doc.deleted ? null : doc.text}/>}
      {doc.conflict && <Alert>The source changed on disk. Open it to compare.</Alert>}
      {discard === doc.id && <div className="note-box row between wrap">
        <p>Discard {skillOf(doc.id) ? 'this skill’s drafts' : 'this draft'}?</p>
        <button className="button danger" disabled={action.busy} onClick={()=>action.act(async () => {
          const skill = skillOf(doc.id)
          if(skill) await call('undoSkill',{id:skill})
          else await call('discard',{id:doc.id,version:doc.version})
          await reload()
          await draft.refresh()
          setDiscard('')
          refresh()
        })}>Discard draft</button>
      </div>}
    </div>)}
    {setup.linkDrafts.map(id=><div className="row between" key={id}>
      <span>Changed app links for {id}</span>
      <button className="link" onClick={()=>action.act(()=>source('shared/skills/'+id+'/SKILL.md'))}>Open skill</button>
    </div>)}
  </Dialog>
}
