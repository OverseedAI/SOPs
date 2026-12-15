import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { ChevronDown, ChevronLeft, ChevronRight, Ellipsis, PanelRight } from 'lucide-react'
import { call, policy, shared, type Setup, type Section, type RuleHint } from './api'
import { useDesk, useEditorFocus } from './desk'
import { Alert, Menu, Select, useLoad } from './components/Controls'
import { MarkdownEditor } from './editor/MarkdownEditor'

export function sourceTitle(id:string, setup:Setup, platform:string) {
  if (id === shared) return 'Shared instructions'
  if (id === policy) return 'Coding memory policy'
  const parts = id.split('/')
  const app = (name:string) => setup.agents.find(a => a.id === name)?.name ?? name
  if (id.startsWith('shared/skills/')) return 'Skill · ' + parts[2].replaceAll('-', ' ') + (parts[3] === 'SKILL.md' ? '' : ' · ' + parts.slice(3).join('/'))
  if (parts[0] === 'agents') return app(parts[1])
  if (parts[0] === 'hosts') {
    const computer = parts[1] === setup.host ? 'this ' + platform : parts[1]
    return parts[2] === 'host.md' ? computer[0].toUpperCase() + computer.slice(1)
      : app(parts[2].slice(0,-3)) + ' on ' + computer
  }
  return id
}

export function audience(id:string, setup:Setup, platform:string) {
  const apps = setup.agents.filter(a => a.enabled && !(setup.policy && a.id === 'opencode'))
  if (id === shared) {
    if (!apps.length) return 'Choose which apps get these instructions'
    if (setup.policy && setup.agents.some(a => a.enabled && a.id === 'opencode')) return 'Goes to connected apps except OpenCode'
    if (apps.length === 1) return 'Goes to ' + apps[0].name + ' on this ' + platform
    return 'Goes to all ' + apps.length + ' connected apps'
  }
  if (id === policy) return 'Used by coding agents with the memory policy'
  if (id.startsWith('agents/')) return 'Only for ' + sourceTitle(id,setup,platform) + ' on each computer'
  if (id.endsWith('/host.md')) return 'Only for connected apps on ' + sourceTitle(id,setup,platform)
  return 'No other agent or computer gets this'
}

export function ReviewButton() {
  const {setup, changes, draft, review, show} = useDesk()
  return <div className="review-actions">
    {draft.saving ? <span className="muted" role="status">Saving…</span> :
      changes > 0 && <button className="draft-count muted" title="Saved privately on this computer" onClick={() => show({type:'manageDrafts'})}>
        {changes} private {changes === 1 ? 'edit' : 'edits'}</button>}
    <button className="button primary" onClick={() => review(setup.git ? 'publish' : 'apply')}>
      {setup.git ? 'Review and publish' : 'Review changes'}
    </button>
  </div>
}

function Targets() {
  const {agent,host,target,setup,info} = useDesk()
  return <div className="target-pickers">
    <Select label="Preview for app" value={agent} onChange={id => target(id,host)}>
      {setup.agents.map(a => <option key={a.id} value={a.id}>{a.name}</option>)}
    </Select>
    <span className="muted">on</span>
    <Select label="Preview on computer" value={host} onChange={id => target(agent,id)}>
      {setup.hosts.map(h => <option key={h} value={h}>{h === setup.host ? 'This ' + info.platform : h}</option>)}
    </Select>
  </div>
}

function usePreview() {
  const {agent,host,draft,revision} = useDesk()
  const current = draft.doc
  const state = useLoad(() => call('preview',{agent,host}), [agent,host,revision,current?.version,current?.id])
  const sections = state.data?.sections.map(section => section.source === current?.id && current.dirty
    ? {...section,text:current.text} : section)
  return {...state,sections}
}

export function RuleChecks({hints, label, close, incoming}: {hints?: RuleHint[], label?: string, close?:()=>void, incoming?:boolean}) {
  const {setup, info, source, task} = useDesk()
  if (!hints?.length) return null
  const repeats = hints.filter(h => h.repeated).length
  const conflicts = hints.length - repeats
  const summary = [
    conflicts ? conflicts + (conflicts === 1 ? ' possible conflict' : ' possible conflicts') : '',
    repeats ? repeats + (repeats === 1 ? ' repeated line' : ' repeated lines') : '',
  ].filter(Boolean).join(' · ')
  return <details className="rule-checks">
    <summary>{label && label+' · '}{summary}</summary>
    <p>Both lines apply here. Keep both or edit the source you want to change.</p>
    {hints.map(({first,second,repeated},i)=><div className="rule-pair" key={i}>
      <strong>{repeated ? 'Repeated line' : 'Possible conflict'}</strong>
      {[first,second].map(hit=>{
        const title = sourceTitle(hit.id,setup,info.platform)+' · Line '+hit.line
        return <div key={hit.id+'-'+hit.line}>
          {incoming ? <small>{title}</small> : <button className="link" onClick={()=>task(async()=>{
            await source(hit.id,hit.line)
            close?.()
          })}>{title}</button>}
          <p>{hit.text}</p>
        </div>
      })}
    </div>)}
  </details>
}

function PreviewPanel({close,overlay}:{close:()=>void,overlay:boolean}) {
  const {source,draft,setup,info,pageTo,task,agent,host,show} = useDesk()
  const {data,sections,error,busy} = usePreview()
  const dismiss = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (overlay) dismiss.current?.focus()
  }, [overlay])
  const selected = setup.agents.find(a => a.id === agent)
  const accessible = sections?.some(s => s.source === draft.doc?.id)
  return <aside className="preview-panel" aria-label="Instruction preview" onKeyDown={event => {
    if (event.key === 'Escape') close()
  }}>
    <div className="row between">
      <h2>Preview for</h2>
      <button ref={dismiss} className="button compact" onClick={close}>Hide preview</button>
    </div>
    <Targets/>
    <p className="hint">This won’t change who gets the document.</p>
    {error && <Alert>{error}</Alert>}
    {sections && <div className="layer-list" aria-busy={busy}>
      {sections.map((section,index) => {
        const current = section.source === draft.doc?.id
        const title = sourceTitle(section.source,setup,info.platform)
        const excerpt = section.text.split(/\r?\n/).find(s => !!s.trim() && !s.startsWith('#'))?.replace(/^\s*[-*]\s*/, '')
        const isPolicy = section.source === policy
        const isShared = section.source === shared
        const heading = isShared || isPolicy ? title : 'Added for ' + (section.source.endsWith('/host.md') && title.startsWith('This ') ? 'this ' + info.platform : title)
        return <button key={section.source} type="button" aria-current={current ? 'true' : undefined}
          className={'layer ' + (isShared ? 'first' : isPolicy ? 'policy' : '')}
          onClick={() => task(async () => {
            await source(section.source)
            if (overlay) close()
          })}>
          <span>
            <strong>{heading}</strong>
            {!isPolicy && <small>{isShared ? 'This document always comes first' : excerpt || (section.text ? 'Open instructions' : 'Add instructions')}</small>}
          </span>
          {current ? index > 0 && <small className="green">Editing</small> : <ChevronRight size={16}/>}
        </button>
      })}
    </div>}
    {!accessible && sections && <p className="hint">The open document doesn’t apply to this preview.</p>}
    {!busy && !draft.doc?.dirty && <RuleChecks hints={data?.hints} close={overlay ? close : undefined}/>}
    <p className="hint">Additions are kept separately. They never change the shared instructions.</p>
    <button className="button full" onClick={() => pageTo('preview')}>Preview the full result</button>
    {host !== setup.host ? <p className="hint">This is the expected result. Installation on {host} is unverified.</p> :
      !selected?.enabled && <p className="hint">{selected?.name} is available for preview. <button className="link" onClick={() => show({type:'agents'})}>Connect an app</button></p>}
  </aside>
}

function useHeadings(text:string) {
  return useMemo(() => {
    const headings:{title:string,line:number}[] = []
    let fence = ''
    text.split(/\r?\n/).forEach((line,index) => {
      const marker = line.match(/^ {0,3}(\x60{3,}|~{3,})/)?.[1]
      if (marker) {
        if (!fence) fence=marker
        else if (marker.startsWith(fence)) fence=''
      }
      const match = line.match(/^ {0,3}#{1,6}\s+(.+)$/)
      if (!fence && match) headings.push({title:match[1],line:index+1})
    })
    return headings
  }, [text])
}

export function SourceEditor({description}: {description?:ReactNode}) {
  const {draft,editor,setup} = useDesk()
  const {doc} = draft
  useEditorFocus(doc?.id)
  if (!doc) return null
  const label = doc.id === shared ? 'Shared instructions' : doc.id
  const placeholder = doc.id === shared
    ? 'Write the instructions you want your AI agents to follow…'
    : 'Write only what you want to add here…'
  return <div className="source-content">
    {description}
    <MarkdownEditor ref={editor} docId={setup.root+'/'+doc.id} value={doc.text} onChange={draft.change}
      ariaLabel={label} base={doc.base ?? ''} autoFocus placeholder={placeholder}
      readOnly={!!setup.readOnly || doc.deleted} />
  </div>
}

export function Instructions() {
  const {draft,editor,source,task,show,info,setup,notify} = useDesk()
  const [visible,setVisible] = useState(() => window.innerWidth >= 1040)
  const [compact,setCompact] = useState(() => window.innerWidth <= 970)
  const closePreview = () => {
    setVisible(false)
    editor.current?.focus()
  }
  const doc = draft.doc
  const headings = useHeadings(doc?.text ?? '')
  useEffect(() => {
    const media = window.matchMedia('(max-width: 970px)')
    const hide = () => {
      setCompact(media.matches)
      if (media.matches) setVisible(false)
    }
    media.addEventListener('change',hide)
    return () => media.removeEventListener('change',hide)
  },[])
  if (!doc) return <main className="boot" role="status">Opening your instructions…</main>
  const title = sourceTitle(doc.id,setup,info.platform)
  const count = setup.agents.filter(a => a.enabled).length
  return <main className="workspace">
    <section className="editor-pane" aria-label="Instructions" inert={compact && visible}>
      <div className="doc-head">
        <div className="doc-title">
          {doc.id !== shared && <button className="back" onClick={() => task(() => source(shared))}>
            <ChevronLeft size={14}/> Shared instructions</button>}
          <h1>{title} <code>{doc.id}</code></h1>
          <button className="scope" onClick={() => show({type:count ? 'audience' : 'agents'})}>
            {audience(doc.id,setup,info.platform)}<ChevronDown size={14}/>
          </button>
        </div>
        <div className="doc-buttons">
          {!visible && <button className="button compact" onClick={() => setVisible(true)}><PanelRight size={15}/>Show preview</button>}
          <Menu label="Jump to" className="jump">
            <button onClick={() => editor.current?.find()}>Find in this file</button>
            {headings.map(h => <button key={h.line} onClick={() => editor.current?.reveal(h.line)}>{h.title}</button>)}
          </Menu>
          <Menu label={<><Ellipsis size={17}/><span className="sr">Document options</span></>} chevron={false}>
            <button onClick={() => task(async () => {await draft.save();notify('Saved privately on this computer.')})}>Save private draft</button>
            <button onClick={() => show({type:'capture'})}>Add a quick note</button>
            <button onClick={() => show({type:'move'})}>Move selected text…</button>
            <button onClick={() => task(async () => {if (await call('export',{text:doc.text})) notify('Exported a Markdown copy.')})}>Export a copy…</button>
            <button onClick={() => editor.current?.find()}>Find in this file</button>
          </Menu>
          <ReviewButton/>
        </div>
      </div>
      <SourceEditor/>
    </section>
    {visible && <PreviewPanel overlay={compact} close={closePreview}/>}
  </main>
}

function PreviewSection({section}:{section:Section}) {
  const {setup,info,task,source} = useDesk()
  const title = sourceTitle(section.source,setup,info.platform)
  const edited = setup.drafts.includes(section.source)
  const headings = useHeadings(section.text)
  const lines = section.text.split(/\r?\n/)
  const fold = headings.length > 1 && section.source === shared
  const [all,setAll] = useState(!fold)
  return <section className="combined-section">
    <div><h2>{section.source === shared || section.source === policy ? title : 'Added for ' + title.replace(/^This /, 'this ')}</h2>
      {edited && <small className="green">Private edit</small>}
    </div>
    <div className="prose">
      {!section.text && <p className="muted">No additions</p>}
      {headings.length === 0 ? <p>{section.text}</p> : <>
        {headings[0].line > 1 && <p>{lines.slice(0,headings[0].line-1).join('\n')}</p>}
        {headings.map((h,i) => <details key={h.line} open={all || i === 0}>
          <summary><span className="marker">{lines[h.line-1].match(/^#+/)?.[0]}</span> {h.title} <ChevronRight size={14}/></summary>
          <p>{lines.slice(h.line,(headings[i+1]?.line ?? lines.length+1)-1).join('\n')}</p>
        </details>)}
      </>}
    </div>
    <div className="mini-stack">
      <button className="link" onClick={() => task(() => source(section.source))}>{section.source === policy ? 'Open policy' : 'Edit source'}</button>
      {fold && <button className="link muted" onClick={() => setAll(v=>!v)}>{all ? 'Collapse' : 'Show all text'}</button>}
    </div>
  </section>
}

export function Combined() {
  const {agent,host,setup,info,source,task,notify} = useDesk()
  const app = setup.agents.find(a => a.id === agent)
  const {data,sections,error} = usePreview()
  const [raw,setRaw] = useState(false)
  const target = host === setup.host ? 'this ' + info.platform : host
  return <main className="editor-pane">
    <div className="doc-head">
      <div className="doc-title">
        <button className="back" onClick={() => task(() => source(shared))}><ChevronLeft size={14}/>Shared instructions</button>
        <h1>What {app?.name} would read on {target} <code>{host === setup.host && app?.output}</code></h1>
        <p className="muted">Read-only preview. The original sources stay separate.</p>
      </div>
      <div className="doc-buttons">
        <Targets/>
        <ReviewButton/>
      </div>
    </div>
    <div className="scroll">
      <div className="combined">
        {error && <Alert>{error}</Alert>}
        <RuleChecks hints={data?.hints}/>
        {raw ? <pre className="full-text">{data?.text}</pre> : sections?.map(s => <PreviewSection key={s.source} section={s}/>)}
        <div className="row wrap end-actions">
          <button className="button" onClick={() => setRaw(v=>!v)}>{raw ? 'Show sources' : 'Show exact file'}</button>
          <button className="button" onClick={() => task(async () => {
            if(data && await call('export',{text:data.text})) notify('Exported a Markdown copy.')
          })}>Export a copy…</button>
        </div>
      </div>
    </div>
  </main>
}
