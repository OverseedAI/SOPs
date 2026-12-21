import { lazy, Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { Check, ChevronDown, CircleAlert, X } from 'lucide-react'
import { call, problem, shared, skillOf, type Source, type Summary } from './api'
import { Alert, Mark, Menu } from './components/Controls'
import { DeskContext, useDesk, type Desk, type Flow, type Page, type Panel } from './desk'
import type { EditorHandle } from './editor/MarkdownEditor'
import { usePrivateSync } from './usePrivateSync'
import { useDraft } from './useDraft'
import { AppUpdates, takePosition, UpdateButton, useAppUpdates } from './AppUpdates'
import { SetupFlow } from './SetupFlow'
import wordmark from './wordmark.svg'

const Instructions = lazy(() => import('./Instructions').then(module => ({default:module.Instructions})))
const Combined = lazy(() => import('./Instructions').then(module => ({default:module.Combined})))
const Skills = lazy(() => import('./Skills').then(module => ({default:module.Skills})))
const Prompts = lazy(() => import('./Prompts'))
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
  const [promptId, setPromptId] = useState<string>()
  const [promptVisit, setPromptVisit] = useState(0)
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
          if (position.page === 'skills' || position.page === 'preview' || position.page === 'prompts') {
            setPromptId(position.promptId)
            setPage(position.page)
          }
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
      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.defaultPrevented || document.querySelector('dialog[open]')) return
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
          if (page === 'prompts') return
          task(async () => { await draft.save(); notify('Saved privately on this computer.') })
          break
        case 'j':
          e.preventDefault()
          show({type:'capture'})
          break
        case '1':
        case '2':
        case '3':
          e.preventDefault()
          pageTo(e.key === '1' ? 'instructions' : e.key === '2' ? 'skills' : 'prompts')
      }
    }
    window.addEventListener('keydown',key)
    return () => window.removeEventListener('keydown',key)
  },[setup,flow,panel,task,draft.save,pageTo,page,updates.open])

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

  const paused = !!flow || !!panel || updates.open || !draft.doc || draft.doc.dirty || draft.saving || !!setup?.readOnly
  const sync = usePrivateSync(setup, paused, reload, draft.refresh)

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
    const position = setup && draft.doc ? {root:setup.root, id:draft.doc.id, page, agent, host, promptId} : undefined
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
    ...actions, setup, sync, page, pageTo, panel, show, source, editor, focusRequest, draft,
    openPrompt: id => {
      setPromptId(id)
      setPromptVisit(v => v + 1)
      pageTo('prompts')
    },
    agent, host: host || setup.host, target: (a,h) => {setAgent(a);setHost(h)},
    changes,revision, review: (action = 'apply',copiesFor,skill) => task(async () => {
      await draft.save()
      if (!skill && !copiesFor && action === 'apply' && !setup.readOnly) {
        const pending = new Set([...setup.linkDrafts, ...setup.drafts.map(skillOf)])
        if (draft.doc?.dirty) pending.add(skillOf(draft.doc.id))
        const [id] = pending
        if (id && pending.size === 1) {
          skill = (await call('skills')).find(item =>
            item.id === id && item.shared && !item.removed && !item.renameOrigin)
        }
      }
      show({type:'review', action, copiesFor, skill})
    }),task
  }
  return <DeskContext.Provider value={context}>
    <div className={os}>
      <Toolbar updates={updates}/>
      {updatePanel}
      {setup.readOnly && <div className="global-alert"><Alert>{setup.readOnly} You can inspect and export your work.</Alert></div>}
      {draft.doc?.external || draft.doc?.conflict ? <div className="global-alert warning">
        The saved file changed. Your draft is still here.
        <button className="link" onClick={() => show({type:'conflict'})}>Compare versions</button></div> : null}
      <Suspense fallback={<main className="boot" role="status">Opening document…</main>}>
        {page === 'prompts' ? <Prompts key={promptVisit} selected={promptId} select={setPromptId} /> :
          page === 'skills' ? <Skills /> : page === 'preview' ? <Combined /> : <Instructions />}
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
  const {page,pageTo,show,info,draft,task,review,flow,sync} = useDesk()
  const cloudUpdate = sync.needsReview || !!sync.error
  const shortcut = info.system === 'macos' ? '⌘' : 'Ctrl+'
  const active = info.computers.filter(c => c.incoming).length
  function panel(p:Panel) {
    task(async () => { await draft.save(); show(p) })
  }
  return <header className="bar" data-tauri-drag-region="">
    <Brand/>
    <nav aria-label="Workspace" className="tabs">
      <button aria-current={page === 'instructions' || page === 'preview' ? 'page' : undefined} onClick={() => pageTo('instructions')}>Instructions</button>
      <button aria-current={page === 'skills' ? 'page' : undefined} onClick={() => pageTo('skills')}>Skills
        {sync.skills.incoming.length > 0 && <> <span className="badge">{sync.skills.incoming.length}
          <span className="sr">{sync.skills.incoming.length===1 ? ' skill request' : ' skill requests'}</span></span></>}
      </button>
      <button aria-current={page === 'prompts' ? 'page' : undefined} onClick={() => pageTo('prompts')}>Prompts</button>
    </nav>
    <div className="end update-controls">
      <UpdateButton updates={updates}/>
      <Menu label={<>{(active > 0 || cloudUpdate) && <span className="badge">{active + Number(cloudUpdate)}</span>}Manage <ChevronDown size={14}/></>} chevron={false}>
        <button onClick={() => show({type:'search'})}>Search SOPs <kbd>{shortcut}K</kbd></button>
        <button onClick={() => panel({type:'capture'})}>Quick note <kbd>{shortcut}J</kbd></button>
        <button onClick={() => panel({type:'manageDrafts'})}>Private edits</button>
        <hr/>
        <button onClick={() => panel({type:'agents'})}>Connected apps</button>
        <button onClick={() => panel({type:'cloud'})}>Private sync {sync.label && <small>{sync.label}</small>}</button>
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
