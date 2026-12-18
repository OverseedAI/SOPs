import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Check, ChevronLeft, ChevronRight } from 'lucide-react'
import { call, shared, skillFile, skillOf, toggle, type Activity, type Inspection, type Incoming } from './api'
import type { Flow, ShellActions } from './desk'
import { Alert, Mark, Select, useAction, useLoad } from './components/Controls'
import { CloudConnect } from './CloudConnect'
import { Diff, FileChange } from './components/Diff'
import { ReviewLink, SharedSkillLinks, useReplacements } from './components/ReviewChoices'

type Props = ShellActions & { current: Flow }

function Intro({title, intro, children}: {title: string, intro: ReactNode, children: ReactNode}) {
  return <main className="onboarding">
    <section className="intro">
      <Mark large/>
      <h1>{title}</h1>
      <p className="muted">{intro}</p>
      {children}
    </section>
  </main>
}

function Next({title, text, click}: {title:string, text:string, click:()=>void}) {
  return <button className="next" onClick={click}>
    <span><strong>{title}</strong><small>{text}</small></span>
    <ChevronRight size={16}/>
  </button>
}

export function SetupFlow(props:Props) {
  const {info,update,flow,current} = props
  const [name,setName] = useState(info.setup?.name ?? info.suggestion)
  const [code,setCode] = useState('')
  const [inspection,setInspection] = useState<Inspection>()
  const {busy,error,act,setError} = useAction()
  const joining = useRef(false)
  const start = () => act(async () => {
    const data = await call('start',{name:info.suggestion})
    update(data)
    flow()
  })
  const inspect = (root?:string|null,host?:string) => act(async () => {
    const folder = root === undefined ? await call('pick',{kind:'folder'}) : root
    if (!folder && root !== null) return
    const result = await call('inspect',{root:folder ?? undefined, name:info.setup?.name ?? info.suggestion,host})
    setInspection(result)
    flow({type:'import'})
  })
  const cancel = () => {
    joining.current=false
    void call('cancel').catch(() => undefined)
    setError('')
    setCode('')
    flow()
  }
  const ask = () => act(async () => {
    joining.current=true
    const id = await call('join',{code, name:name.trim()})
    if (joining.current) {
      setCode('')
      flow({type:'incoming',id})
    }
  })
  if (current.type === 'invite') return <Invite {...props}/>
  if (current.type === 'cloudIncoming') return <Receive {...props} version={current.version} name={name}/>
  if (current.type === 'incoming') return <Receive {...props} id={current.id} name={name}/>
  if (current.type === 'folders' && info.setup) {
    return <Intro title="Setup folder" intro="Each setup keeps its own private edits, backups and computer connections. Switching leaves your apps’ files untouched.">
      <div className="stack join">
        <div><h3>{info.setup.external ? 'Open folder' : 'Local setup'}</h3><code>{info.setup.root}</code></div>
        {error && <Alert>{error}</Alert>}
        <button className="button primary" disabled={busy} onClick={() => inspect()}>Open an existing setup folder…</button>
        {info.setup.external && <button className="button" disabled={busy} onClick={() => inspect(null)}>Use local setup</button>}
        <button className="back" onClick={() => flow()}><ChevronLeft size={16}/>Back to SOPs</button>
      </div>
    </Intro>
  }
  if (current.type === 'import' && inspection) {
    const {setup, fingerprint, hosts, existing, shared: contents} = inspection
    return <Intro title={inspection.returning ? 'Return to this setup?' : 'Open this setup?'} intro={inspection.returning
      ? 'Your saved drafts, history and computer connections will be available again.'
      : <>This setup supports <strong>{Object.values(setup.agents).map(a => a.name).join(', ')}</strong>. No scripts will run.</>}>
      <div className="stack join">
        <code>{setup.root}</code>
        <label className="field">Use these computer-specific instructions
          <Select label="This computer" disabled={inspection.returning || !setup.external || hosts.length < 2} value={setup.host} onChange={h => inspect(setup.root,h)}>
            {hosts.map(h => <option key={h} value={h}>{h}</option>)}
          </Select>
        </label>
        <details><summary>Read the shared instructions</summary><pre className="file-view">{contents || 'Empty document'}</pre></details>
        {existing.length > 0 && <p className="note-box">Existing files for {existing.map(id => setup.agents[id]?.name).join(', ')} will stay untouched. {inspection.returning ? 'Review any changes before applying.' : 'Connect apps individually after opening.'}</p>}
        {setup.readOnly && <Alert>{setup.readOnly} You can inspect and export this setup.</Alert>}
        {error && <Alert>{error}</Alert>}
        <div className="row wrap end-actions">
          <button className="button" onClick={cancel}>Back</button>
          <button className="button primary" disabled={busy} onClick={() => act(async () => {
            const next = await call('start',{root:setup.external ? setup.root : undefined,name:setup.name,host:setup.host,
              confirmation:fingerprint,switchFrom:info.setup?.root})
            if (info.setup) {
              const {clearEditorCache} = await import('./editor/MarkdownEditor')
              clearEditorCache()
              props.reopen()
            } else {
              update(next)
              flow()
            }
          })}>{setup.readOnly ? 'Open read-only' : 'Open setup'}</button>
        </div>
      </div>
    </Intro>
  }
  if (current.type === 'join') return <Intro title="Join a nearby computer" intro={
    <>To get a code, open SOPs on the other computer and choose <strong>Manage → Computers → Add nearby computer</strong>.</>}>
    <form className="stack join" onSubmit={e => {e.preventDefault();ask()}}>
      <label className="field">Six-digit code
        <input autoFocus inputMode="numeric" autoComplete="one-time-code" className="pair-code" placeholder="000 000"
          disabled={busy} value={code.replace(/^(\d{3})(\d+)/,'$1 $2')} onChange={e=>setCode(e.target.value.replace(/\D/g,'').slice(0,6))}/>
      </label>
      <label className="row between join-name"><span className="muted">The other computer will see this name</span>
        <input value={name} onChange={e => setName(e.target.value)} maxLength={64} disabled={busy}/>
      </label>
      {error && <Alert>{error}</Alert>}
      <div className="row between wrap">
        <p className="muted grow" role="status">{busy ? <>Waiting for approval on the other computer…</> : <>
          Next, you’ll <strong>approve {name || 'this computer'} on the other computer</strong>.<br/>Both computers need to be on the same network.</>}</p>
        {busy ? <button type="button" className="button" onClick={cancel}>Cancel</button> :
          <button type="submit" className="button primary main-action" disabled={code.length!==6 || !name.trim()}>Ask to join</button>}
      </div>
    </form>
    {!busy && (info.setup ? <button className="back join" onClick={cancel}><ChevronLeft size={16}/>Back to SOPs</button> :
      <div className="secondary"><h2>Or start another way</h2>
        <Next title="Start on this computer" text="No account needed" click={start}/>
        <Next title="Open an existing setup folder" text="If you’ve used SOPs before" click={() => inspect()}/>
      </div>)}
  </Intro>
  return <Intro title="Welcome to SOPs" intro="Write shared instructions once, then choose which AI agents receive them.">
    <button className="button primary main-action welcome-start" onClick={start} disabled={busy}>Start on this computer</button>
    <p className="muted">Go straight to writing your shared instructions.<br/>No account or internet needed.</p>
    {error && <div className="join"><Alert>{error}</Alert></div>}
    <div className="secondary">
      <h2>Already use SOPs?</h2>
      <Next title="Open a private invitation" text="Connect to a shared workspace" click={() => flow({type:'cloudJoin'})}/>
      <Next title="Join a nearby computer" text="Use a six-digit code on the same network" click={() => { setError(''); flow({type:'join'}) }}/>
      <button className="open-folder" onClick={() => inspect()}>Open an existing setup folder</button>
    </div>
    {current.type==='cloudJoin' && <CloudConnect initialName={name} start={!info.setup} pending={!!info.setup?.cloud?.pending}
      close={()=>{void props.reload().then(()=>flow()).catch(err=>props.report(String(err)))}} ready={async()=>{
        await props.reload()
        flow()
        const status=await call('cloudStatus').catch(()=>null)
        if (status?.head) flow({type:'cloudIncoming',version:status.head})
        else props.notify('Connected. Open Manage → Private sync to publish a version.')
      }}/>}
  </Intro>
}

function Invite(props:Props) {
  const {info,flow,reload,notify} = props
  const {data,error,setData,setError,refresh} = useLoad(() => call('invite'),[])
  const {act,busy,error:cancelError} = useAction()
  useEffect(() => {
    if (!data?.code && !data?.requestId) return
    let active = true
    const timer = window.setInterval(() => {
      call('nearby').then(next => { if (active) setData(next) }).catch(err => {if (active) setError(String(err))})
    },1200)
    return () => { active = false; window.clearInterval(timer) }
  },[data?.code,data?.requestId,setData,setError])
  const cancel = () => act(async () => { await call('cancel'); flow() })
  if(data?.requestId && data.requester) return <Approve {...props} activity={data} cancel={cancel} done={async () => {
    await reload()
    notify('Approved ' + data.requester + '. Waiting for a local review there.')
    flow()
  }}/>
  const message = data?.error || error || cancelError
  return <main className="onboarding pairing-page"><section>
    <button className="back" onClick={cancel}><ChevronLeft size={15}/>Back to SOPs</button>
    <h1>Add nearby computer</h1>
    <p className="muted">Both computers need to be on the same network.</p>
    <ol className="instructions-list">
      <li><h3>Open <strong>SOPs</strong> on the other computer</h3><small>It can be a Mac, Windows or Linux computer.</small></li>
      <li><h3>Choose <strong>Join a nearby computer</strong></h3></li>
      <li><h3>Enter this code</h3>
        <div className="invite-code">
          {data?.code && <b>{data.code.slice(0,3)} {data.code.slice(3)}</b>}
          {message && <Alert>{message}</Alert>}
          <div className="row between wrap">
            <span>{data?.code ? 'Expires in ' + (data.seconds > 60 ? Math.ceil(data.seconds/60)+' minutes' : 'less than a minute') : message ? 'Check local network access.' : 'Creating your invitation…'}</span>
            <button className="link" onClick={() => {setData(undefined); refresh()}}>Get a new code</button>
          </div>
        </div>
      </li>
    </ol>
    <div className="row between">
      <div><strong>Waiting for the other computer</strong><p className="muted">It can’t join until you approve it here, on {info.setup?.name}.</p></div>
      <button className="button" disabled={busy} onClick={cancel}>Cancel</button>
    </div>
  </section></main>
}

function Approve({activity,cancel,done,info}:Props & {activity:Activity,cancel:()=>void,done:()=>Promise<void>}) {
  const [selected,setSelected] = useState<string[]>([])
  const [choose,setChoose] = useState(false)
  const {data,error,busy} = useLoad(() => call('offer',{selected}),[selected])
  const list = useLoad(() => call('shareChoices'),[])
  const label = (path:string) => {
    if (path === shared) return 'Shared instructions'
    const id = skillOf(path)
    if (id) return id + ' · ' + path.split('/').slice(3).join('/')
    const app = path.split('/')[1]
    return (info.setup?.agents.find(agent => agent.id === app)?.name ?? app) + ' additions'
  }
  const chooseFile = (path:string) => {
    const id = skillOf(path)
    if (id && path === skillFile(id) && selected.includes(path)) {
      setSelected(selected.filter(file => skillOf(file) !== id))
    } else setSelected(toggle(selected,path))
  }
  const send = useAction()
  const name = activity.requester
  return <main className="onboarding pairing-page"><section>
    <h1>Share instructions with {name}?</h1>
    <p className="muted">This computer entered the right code. Nothing has been shared yet.</p>
    <div className="join"><h3>If you approve, {name} can get</h3>
      <p className="muted">Only what’s listed here, exactly as it’s written.</p>
      <div className="boxed">
        {!busy && data && !error && Object.entries(data.files).map(([file, text]) =>
          <details key={file} className="tinted">
            <summary className="item"><Check size={18}/>
              <span className="grow"><strong>{label(file)}</strong>
                <small>Applied version · {file}</small></span><span className="button compact">Read</span></summary>
            <pre className="file-view">{text}</pre>
          </details>)}
        <div className="item"><div><strong>App additions and skills</strong><small>{selected.length ? 'Only selected files' : 'Optional. None selected.'}</small></div>
          <button className="button" onClick={() => setChoose(v=>!v)}>{choose ? 'Done' : 'Choose files'}</button></div>
        {choose && <div className="stack note-box">
          {list.error && <Alert>{list.error}</Alert>}
          {!list.busy && !list.error && !list.data?.length && <p>Apply app additions or skill notes locally to offer them here.</p>}
          {list.data?.map(path => {
            const id = skillOf(path)
            if (id && path !== skillFile(id) && !selected.includes(skillFile(id))) return null
            return <label className="check" key={path}>
              <input type="checkbox" checked={selected.includes(path)} onChange={() => chooseFile(path)}/>{label(path)}
            </label>
          })}
        </div>}
      </div>
    </div>
    <div className="stack">
      <div><h3>Future updates are included</h3><p className="muted">{name} can get new versions of the selected files when you publish them. Both apps need to be open on the same network.</p></div>
      <div><h3>Stays on {info.setup?.name}</h3><p className="muted">Private drafts, passwords, other computers’ settings, scripts and chat history.</p></div>
      {(error || send.error) && <Alert>{error || send.error}</Alert>}
      <hr/>
      <div className="split-actions">
        <button className="button" onClick={cancel}>Decline</button>
        <button className="button primary" disabled={busy || send.busy || !!error || !data} onClick={() => send.act(async () => {
          if (!data || !activity.requestId) return
          await call('approve',{requestId:activity.requestId,selected,revision:data.revision})
          await done()
        })}>Approve {name}</button>
      </div>
      <small className="center">Every change is reviewed on {name} before it is applied.</small>
    </div>
  </section></main>
}

function Receive({id,version,name,info,reload,notify,flow,refreshDraft}:Props & {id?:string,version?:number,name:string}) {
  const [targets,setTargets] = useState<string[] | null>(null)
  const replacements = useReplacements()
  const nextDecision = useRef<HTMLDivElement>(null)
  const [all,setAll] = useState(false)
  const action = useAction()
  const incoming = (token?:string) => {
    const options = {targets:targets ?? [], overwrite:replacements.overwrite, token}
    return version ? call('cloudReceive',{version,...options}) : call('incoming',{id:id!,...options})
  }
  const {data,error,busy,refresh} = useLoad<Incoming>(async () => {
    const next = await incoming()
    replacements.verify(next.review.plan.changes)
    return next
  },[id,version,targets,replacements.overwrite])
  const review = data?.review
  useEffect(() => {
    if (!review || targets) return
    if (version && info.setup?.sync?.files.length) {
      const approved = info.setup.sync.targets
      setTargets(review.apps.filter(a=>approved.includes(a.id) && a.enabled && !a.problem).map(a=>a.id))
      return
    }
    setTargets(review.apps.filter(a=>!a.problem && ((a.enabled && a.managed && a.verified) ||
      (!info.setup && a.installed && !a.exists && a.id !== 'hermes'))).map(a=>a.id))
  },[targets,review,info.setup,version])
  const plan = error ? undefined : review?.plan
  const changes = plan?.changes ?? []
  const visible = review?.apps.filter(a=>all || a.installed || a.enabled || !!targets?.includes(a.id)) ?? []
  const names = review?.apps.filter(a=>targets?.includes(a.id)).map(a=>a.name).join(', ')
  const issues = plan?.blocked.length ?? 0
  const decisions = changes.filter(c=>c.needsApproval || (c.kind === 'source' && review?.conflicts.includes(c.id)))
  const first = issues ? undefined : decisions[0]
  const blocked = issues > 0 || decisions.length > 0 || !!review?.conflicts.length
  const retry = () => {
    action.setError('')
    replacements.reset()
    refresh()
  }
  const leave = () => action.act(async () => {
    if (id && (!info.setup || !info.computers.some(c=>c.id === id && c.verified))) await call('disconnect',{id})
    await reload()
    flow()
  })
  const apply = () => action.act(async () => {
    if (!plan || !targets || blocked || busy || error || action.error) return
    await incoming(plan.token)
    await reload()
    await refreshDraft()
    flow()
    notify(names ? 'Applied and verified on this computer.' : 'Saved the instructions here. No app files changed.')
  })
  return <main className="onboarding pairing-page"><section className="incoming-page stack">
    <div><h1>{version ? 'Review version '+version : info.setup ? 'Review incoming instructions' : 'Finish setting up ' + name}</h1>
      {review && <p className="muted">{version ? 'This is the latest shared version. Files outside this version stay here.' : review.name+' shared an update. Nothing here has changed yet.'}</p>}</div>
    {error && <Alert>{error} <button className="link" disabled={busy || action.busy} onClick={retry}>Refresh review</button></Alert>}
    {busy && <p role="status" className="muted">Checking files…</p>}
    {version && info.setup?.sync?.enabled && <p className="note-box">
      Automatic sync will share future saves to these files and apply updates to {names || 'setup files only'}.
      Conflicts wait for review. You can turn this off in Manage → Private sync.
    </p>}
    {version && info.setup?.external && <div className="note-box mini-stack">
      <strong>Saving updates your existing setup folder</strong>
      <code>{info.setup.root}</code>
      <p>Other tools that sync this folder may share the saved changes.</p>
    </div>}
    {version && review && <details><summary>Read the shared files ({Object.keys(review.files).length})</summary>
      {Object.entries(review.files).map(([path,text])=><div key={path}><code>{path}</code><pre className="file-view">{text}</pre></div>)}
    </details>}
    {review && <div>
      <h2>Which assistant should use your instructions?</h2>
      <hr/>
      <div className="divided">
        {visible.map(agent => {
          const change = changes.find(c=>c.kind==='output' && c.id===agent.id)
          return <div className="stack review-target" key={agent.id} role="group" aria-label={agent.name} tabIndex={-1}
            ref={change && change === first ? nextDecision : null}>
            <label className="check">
              <input type="checkbox" disabled={!!agent.problem || busy || action.busy} checked={targets?.includes(agent.id) ?? false}
                onChange={() => {
                  replacements.forget(agent.id)
                  setTargets(toggle(targets ?? [],agent.id))
                }}/>
              <span><strong>{agent.name}</strong>
                <small>{agent.problem || (agent.exists ? agent.managed && agent.verified ? 'Update the managed instructions.' :
                  'Already has personal instructions. Keep unchecked to leave them as they are.' :
                  'Create an instructions file on this computer.')}</small>
                <code>{agent.output}</code></span>
            </label>
            {change && <><details>
              <summary>Read what will change</summary><Diff before={change.before} after={change.after}/>
            </details>
            {(change.needsApproval || replacements.overwrite.includes(agent.id)) && <label className="check">
              <input type="checkbox" disabled={busy || action.busy} checked={replacements.overwrite.includes(agent.id)} onChange={() => replacements.toggle(change)}/>
              Back up and replace the {agent.name} instructions
            </label>}</>}
          </div>
        })}
      </div>
      {!all && visible.length < review.apps.length && <button className="link" onClick={() => setAll(true)}>Show all supported apps</button>}
    </div>}
    {review && plan && <SharedSkillLinks plan={plan} agents={review.apps}/>}
    {changes.filter(c=>c.kind!=='output').map(change=><div key={change.path} className="review-target" role="group"
      aria-label={change.id} tabIndex={-1} ref={change === first ? nextDecision : null}>
      <FileChange change={change}/>
      {review && change.id in review.drafts && <div className="stack note-box">
        <h3>You also have a private draft</h3>
        <p>Compare your draft with the incoming text. Your private edit stays here for you to resolve after applying.</p>
        <Diff before={review.drafts[change.id]} after={change.after}/>
      </div>}
      {change.kind === 'source' && (review?.conflicts.includes(change.id) || replacements.overwrite.includes(change.id)) && <label className="check">
        <input type="checkbox" disabled={busy || action.busy} checked={replacements.overwrite.includes(change.id)} onChange={() => replacements.toggle(change)}/>
        Back up this local source and use the incoming version
      </label>}
    </div>)}
    {plan?.retained.map(folder=><p className="note-box" key={folder}>SOPs will stop managing this changed skill and keep its local folder intact. <code>{folder}</code></p>)}
    {issues > 0 && <div className="stack review-target" role="group" aria-label="Issues to resolve" tabIndex={-1} ref={nextDecision}>
      {plan?.blocked.map(v=><Alert key={v}>{v}</Alert>)}
    </div>}
    {action.error && <Alert>{action.error} <button className="link" disabled={busy || action.busy} onClick={retry}>Refresh review</button></Alert>}
    <hr/>
    <p>{names ? <>Only <strong>{names}</strong> on this {info.platform} will receive these instructions.</> : 'No assistant files will change.'} SOPs keeps a copy of anything it replaces.</p>
    <div className="row wrap end-actions">
      {!error && !action.error && <ReviewLink count={issues || decisions.length} issue={issues > 0} target={nextDecision}/>}
      <button className="button primary" disabled={!plan || !targets || !!error || !!action.error || action.busy || busy || blocked} onClick={apply}>
        {names ? !info.setup && targets?.length === 1 ? 'Set up '+names+' on this '+info.platform : 'Apply locally' : 'Save instructions here'}
      </button>
      <button className="button" disabled={action.busy} onClick={leave}>{version ? 'Cancel' : 'Leave without changes'}</button>
    </div>
  </section></main>
}
