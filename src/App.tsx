import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { Check, ChevronDown, CircleAlert, X } from 'lucide-react'
import { call, problem, shared, skillOf, type Source, type Summary } from './api'
import { Alert, Mark, Menu } from './components/Controls'
import { DeskContext, useDesk, type Desk, type Flow, type Page, type Panel } from './desk'
import type { EditorHandle } from './editor/MarkdownEditor'
import { useDraft } from './useDraft'
import { AppUpdates, takePosition, UpdateButton, useAppUpdates } from './AppUpdates'
import { SetupFlow } from './SetupFlow'
import wordmark from './wordmark.svg'

const Instructions = lazy(() => import('./Instructions').then(module => ({default:module.Instructions})))
const Combined = lazy(() => import('./Instructions').then(module => ({default:module.Combined})))
const Skills = lazy(() => import('./Skills').then(module => ({default:module.Skills})))
const Panels = lazy(() => import('./Panels').then(module => ({default:module.Panels})))

export function App() {
  const [generation, setGeneration] = useState(0)
  const updates = useAppUpdates()
  return <Workspace updates={updates} key={generation} reopen={() => setGeneration(value => value + 1)}/>
}

function Workspace({reopen, updates}: {reopen: () => void, updates: ReturnType<typeof useAppUpdates>}) {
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
  const opening = useRef(false)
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
    if (draft.doc || opening.current) return
    opening.current = true
    task(async () => {
      try {
        const position = takePosition(setup)
        if (!position) return await source(shared)
        if (setup.agents.some(a => a.id === position.agent)) setAgent(position.agent)
        if (setup.hosts.includes(position.host)) setHost(position.host)
        try {
          await source(position.id)
          if (position.page === 'skills' || position.page === 'preview') setPage(position.page)
        } catch {
          await source(shared)
          notify('Your previous document couldn’t be reopened. Showing shared instructions.')
        }
      } finally { opening.current = false }
    })
  }, [setup,agent,host,source,draft.doc,task])

  useEffect(() => {
    if (!setup || flow || panel || updates.open) return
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
  },[setup,flow,panel,task,draft.save,pageTo,updates.open])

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
  const actions = { info, update, reload, flow:navigate, notify, report, reopen, refreshDraft:draft.refresh }
  const messages = <>
    {error && <div className="toast failure" role="alert"><CircleAlert size={18}/><span>{error}</span>
      <button aria-label="Dismiss message" onClick={() => report('')}><X size={16}/></button></div>}
    {!error && notice && <div className="toast" role="status"><Check size={18}/><span>{notice}</span>
      <button aria-label="Dismiss message" onClick={() => notify('')}><X size={16}/></button></div>}
  </>
  const os = 'shell ' + info.system
  const updatePanel = <AppUpdates updates={updates} install={() => {
    const position = setup && draft.doc ? {root:setup.root, id:draft.doc.id, page, agent, host} : undefined
    void updates.install(draft.leave, position)
  }}/>
  if (!setup || flow) return <div className={os}>
    <div className="bar" data-tauri-drag-region="">
      <Brand />
      {setup && <span className="muted end">{setup.name}</span>}
      {!setup && (!flow || flow.type === 'welcome') && <div className="end"><UpdateButton updates={updates} welcome/></div>}
    </div>
    {updatePanel}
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
      <Toolbar updates={updates}/>
      {updatePanel}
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
  return <div className="brand" data-tauri-drag-region="" role="img" aria-label="SOPs">
    <Mark/>
    <img className="wordmark" src={wordmark} alt=""/>
  </div>
}

function Toolbar({updates}: {updates: ReturnType<typeof useAppUpdates>}) {
  const {page,pageTo,show,info,draft,task,review,flow,setup,panel:opened} = useDesk()
  const [latest,setLatest] = useState(0)
  const device = setup.cloud && !setup.cloud.pending ? setup.cloud.device : null
  const applied = setup.cloud?.applied ?? 0
  const syncing = opened?.type === 'cloud'
  useEffect(() => {
    if (syncing) return
    setLatest(0)
    if (!device) return
    let active = true
    let checking = false
    let last = 0
    const check = async () => {
      if (checking || document.hidden || Date.now() - last < 60000) return
      checking = true
      last = Date.now()
      try {
        const status = await call('cloudStatus')
        if (active && status.device===device) setLatest(status.head)
      } catch {
        last = 0
      } finally { checking = false }
    }
    const interval = window.setInterval(check, 300000)
    window.addEventListener('focus',check)
    window.addEventListener('online',check)
    void check()
    return () => {
      active = false
      window.removeEventListener('focus',check)
      window.removeEventListener('online',check)
      window.clearInterval(interval)
    }
  },[device,applied,syncing])
  const cloudUpdate = !!device && latest>applied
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
    <div className="end update-controls">
      <UpdateButton updates={updates}/>
      <Menu label={<>{(active > 0 || cloudUpdate) && <span className="badge">{active + Number(cloudUpdate)}</span>}Manage <ChevronDown size={14}/></>} chevron={false}>
        <button onClick={() => show({type:'search'})}>Search all files <kbd>{shortcut}K</kbd></button>
        <button onClick={() => panel({type:'capture'})}>Quick note <kbd>{shortcut}J</kbd></button>
        <button onClick={() => panel({type:'manageDrafts'})}>Private edits</button>
        <hr/>
        <button onClick={() => panel({type:'agents'})}>Connected apps</button>
        <button onClick={() => panel({type:'cloud'})}>Private sync {cloudUpdate && <small>Version {latest} ready</small>}</button>
        <button onClick={() => panel({type:'computers'})}>Computers {active ? '('+active+' updates)' : ''}</button>
        <button onClick={() => panel({type:'history'})}>History and recovery</button>
        <button onClick={() => panel({type:'diagnostics'})}>Memory and settings</button>
        <button onClick={() => task(async () => { await draft.save(); flow({type:'folders'}) })}>Setup folder…</button>
        <hr/>
        <button onClick={() => review()}>Review changes</button>
        <hr/>
        <button onClick={updates.show}>
          {updates.ready || updates.app?.installation !== 'automatic' ? 'App updates' : 'Check for app updates…'}
          <small>{updates.app?.version}</small>
        </button>
      </Menu>
    </div>
  </header>
}
