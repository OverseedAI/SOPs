import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { Check, ChevronDown, CircleAlert, X } from 'lucide-react'
import { call, problem, shared, skillOf, type Source, type Summary } from './api'
import { Alert, Mark, Menu } from './components/Controls'
import { DeskContext, useDesk, type Desk, type Flow, type Page, type Panel } from './desk'
import type { EditorHandle } from './editor/MarkdownEditor'
import { useDraft } from './useDraft'
import { SetupFlow } from './SetupFlow'

const Instructions = lazy(() => import('./Instructions').then(module => ({default:module.Instructions})))
const Combined = lazy(() => import('./Instructions').then(module => ({default:module.Combined})))
const Skills = lazy(() => import('./Skills').then(module => ({default:module.Skills})))
const Panels = lazy(() => import('./Panels').then(module => ({default:module.Panels})))

export function App() {
  const [generation, setGeneration] = useState(0)
  return <Workspace key={generation} reopen={() => setGeneration(value => value + 1)}/>
}

function Workspace({reopen}: {reopen: () => void}) {
  const [info, update] = useState<Summary>()
  const [flow,setFlow] = useState<Flow>()
  const [error,report] = useState('')
  const [notice,notify] = useState('')
  const [revision, setRevision] = useState(0)
  const reload = useCallback(async () => {
    const next = await call('summary')
    update(next)
    setRevision(v => v+1)
    return next
  }, [])
  useEffect(() => {
    reload().then(data => {
      const incoming = data.computers.find(v => v.incoming)
      if (!data.setup && incoming) setFlow({type:'incoming',id:incoming.id})
    }).catch(err => report(problem(err)))
  }, [reload])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => notify(''), 5000)
    return () => window.clearTimeout(timer)
  }, [notice])

  const saved = useCallback((doc: Source) => {
    update(previous => {
      if (!previous?.setup) return previous
      const setup = previous.setup
      const drafts = setup.drafts.filter(id => id !== doc.id)
      if (doc.draft) drafts.push(doc.id)
      const move = setup.lastMove
      const lastMove = move && [move.from,move.to].includes(doc.id) ? null : move
      return { ...previous, setup: { ...setup, drafts, lastMove } }
    })
  }, [])
  const draft = useDraft(saved,report)
  const [page,setPage] = useState<Page>('instructions')
  const [panel,show] = useState<Panel>()
  const [agent,setAgent] = useState('codex')
  const [host,setHost] = useState('')
  const editor = useRef<EditorHandle>(null)
  const focusRequest = useRef<{id:string, line?:number} | null>(null)
  const lastInstruction = useRef(shared)
  const lastSkill = useRef<string | null>(null)
  const setup = info?.setup
  const navigate = useCallback((next?:Flow) => {
    show(undefined)
    report('')
    setFlow(next)
  },[])
  const task = useCallback((fn:()=>Promise<unknown>) => {
    report('')
    void fn().catch(err => report(problem(err)))
  },[])

  const source = useCallback(async (id: string, line?: number) => {
    await draft.load(id)
    const skill = skillOf(id)
    if (skill) lastSkill.current = id
    else lastInstruction.current = id
    setPage(skill ? 'skills' : 'instructions')
    show(undefined)
    focusRequest.current = {id,line}
  }, [draft.load])

  const pageTo = useCallback((next: Page) => {
    task(async () => {
      await draft.save()
      if (next === 'instructions') return source(page === 'instructions' ? shared : lastInstruction.current)
      if (next === 'skills' && lastSkill.current) {
        const current = await call('document',{id:lastSkill.current})
        if (!current.deleted && (current.draft || current.disk !== null)) return source(lastSkill.current)
        lastSkill.current = null
      }
      setPage(next)
      show(undefined)
    })
  }, [task,draft.save,page,source])

  useEffect(() => {
    if (!setup) return
    if (!setup.agents.some(a => a.id === agent)) setAgent(setup.agents[0]?.id ?? '')
    if (!setup.hosts.includes(host)) setHost(setup.host)
    if (!draft.doc) task(() => source(shared))
  }, [setup,agent,host,source,draft.doc,task])

  useEffect(() => {
    if (!setup || flow || panel) return
    const key = (e:KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.altKey) return
      switch (e.key.toLowerCase()) {
        case 'f':
          if (!editor.current) return
          e.preventDefault()
          editor.current.find()
          break
        case 'k':
          e.preventDefault()
          show({type:'search'})
          break
        case 's':
          e.preventDefault()
          task(async () => { await draft.save(); notify('Saved privately on this computer.') })
          break
        case 'j':
          e.preventDefault()
          show({type:'capture'})
          break
        case '1':
        case '2':
          e.preventDefault()
          pageTo(e.key === '1' ? 'instructions' : 'skills')
      }
    }
    window.addEventListener('keydown',key)
    return () => window.removeEventListener('keydown',key)
  },[setup,flow,panel,task,draft.save,pageTo])

  const receivers = info?.computers.filter(c => !c.sending).map(c => c.id).join(',') ?? ''
  useEffect(() => {
    if (!receivers || flow) return
    let running = false
    const refresh = async () => {
      if (running || !document.hasFocus()) return
      running = true
      try {
        for (const id of receivers.split(',')) await call('refresh',{id}).catch(() => undefined)
        await reload()
      } finally { running = false }
    }
    void refresh().catch(() => undefined)
    const interval = window.setInterval(() => void refresh().catch(() => undefined), 90000)
    return () => window.clearInterval(interval)
  },[receivers,reload,flow])

  if (!info) return <main className="boot"><Mark large />{error ? <>
    <Alert>{error}</Alert><button className="button" onClick={() => task(reload)}>Try again</button>
  </> : <p role="status">Opening SOPs…</p>}</main>
  const actions = { info, update, reload, flow:navigate, notify, report, reopen }
  const messages = <>
    {error && <div className="toast failure" role="alert"><CircleAlert size={18}/><span>{error}</span>
      <button aria-label="Dismiss message" onClick={() => report('')}><X size={16}/></button></div>}
    {!error && notice && <div className="toast" role="status"><Check size={18}/><span>{notice}</span>
      <button aria-label="Dismiss message" onClick={() => notify('')}><X size={16}/></button></div>}
  </>
  const os = 'shell ' + info.system
  if (!setup || flow) return <div className={os}>
    <div className="bar" data-tauri-drag-region="">
      <Brand />
      {setup && <span className="muted end">{setup.name}</span>}
    </div>
    <SetupFlow {...actions} current={flow ?? {type:'welcome'}} />
    {messages}
  </div>
  const changes = new Set([...setup.drafts, ...setup.linkDrafts.map(id => 'shared/skills/' + id + '/SKILL.md'),
    ...(draft.doc?.dirty ? [draft.doc.id] : [])]).size
  const context:Desk = {
    ...actions, setup, page, pageTo, panel, show, source, editor, focusRequest, draft,
    agent, host: host || setup.host, target: (a,h) => {setAgent(a);setHost(h)},
    changes,revision, review: (action = 'apply') => task(async () => { await draft.save(); show({type:'review', action}) }),task
  }
  return <DeskContext.Provider value={context}>
    <div className={os}>
      <Toolbar />
      {setup.readOnly && <div className="global-alert"><Alert>{setup.readOnly} You can inspect and export your work.</Alert></div>}
      {draft.doc?.external || draft.doc?.conflict ? <div className="global-alert warning">
        This file changed in another editor. Your version is still here.
        <button className="link" onClick={() => show({type:'conflict'})}>Compare versions</button></div> : null}
      <Suspense fallback={<main className="boot" role="status">Opening document…</main>}>
        {page === 'skills' ? <Skills /> : page === 'preview' ? <Combined /> : <Instructions />}
      </Suspense>
      {panel && <Suspense fallback={null}><Panels key={panel.type}/></Suspense>}
      {messages}
    </div>
  </DeskContext.Provider>
}

function Brand() {
  return <div className="brand" data-tauri-drag-region=""><Mark/><strong>SOPs</strong></div>
}

function Toolbar() {
  const {page,pageTo,show,setup,info,draft,task,review,flow} = useDesk()
  const shortcut = info.system === 'macos' ? '⌘' : 'Ctrl+'
  const active = info.computers.filter(c => c.incoming).length
  function panel(p:Panel) {
    task(async () => { await draft.save(); show(p) })
  }
  return <header className="bar" data-tauri-drag-region="">
    <Brand/>
    <nav aria-label="Workspace" className="tabs">
      <button aria-current={page !== 'skills' ? 'page' : undefined} onClick={() => pageTo('instructions')}>Instructions</button>
      <button aria-current={page === 'skills' ? 'page' : undefined} onClick={() => pageTo('skills')}>Skills</button>
    </nav>
    <div className="end">
      <Menu label={<>{active > 0 && <span className="badge">{active}</span>}Manage <ChevronDown size={14}/></>} chevron={false}>
        <button onClick={() => show({type:'search'})}>Search all files <kbd>{shortcut}K</kbd></button>
        <button onClick={() => panel({type:'capture'})}>Quick note <kbd>{shortcut}J</kbd></button>
        <button onClick={() => panel({type:'manageDrafts'})}>Private edits</button>
        <hr/>
        <button onClick={() => panel({type:'agents'})}>Connected apps</button>
        <button onClick={() => panel({type:'computers'})}>Computers {active ? '('+active+' updates)' : ''}</button>
        <button onClick={() => panel({type:'history'})}>History and recovery</button>
        <button onClick={() => panel({type:'diagnostics'})}>Memory and settings</button>
        <button onClick={() => task(async () => { await draft.save(); flow({type:'folders'}) })}>Setup folder…</button>
        <hr/>
        <button onClick={() => review()}>Review changes</button>
        {setup.git && <button onClick={() => review('publish')}>Publish to Git</button>}
      </Menu>
    </div>
  </header>
}
