import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Check, CircleAlert, Clock3, Plus, RefreshCw, X } from 'lucide-react'
import { call, date, skillFile, toggle, type Placement, type Skill, type SkillComputer } from './api'
import { Alert, Select, useAction } from './components/Controls'
import { useDesk } from './desk'
import { IncomingRequest, RemoteCopy } from './SkillRequests'

type Cell = {id:string, name:string, state:Placement, pending?:boolean}
type Selection = {device:string,app:string}

export function SkillReach({skill,file}:{skill:Skill,file?:string}) {
  const {setup} = useDesk()
  if (skill.disabled) return <p className="muted">Disabled. Files and agent assignments are saved in your library.</p>
  const linked = skill.copies.filter(c=>c.status==='Shared link').length
  const copies = skill.copies.filter(c=>c.status==='Managed copy').length
  const sync = setup.sync
  const shared = file && sync?.ready && sync.files.includes(file)
  const direct = linked===1 ? '1 app reads this file directly.' : linked+' apps read this file directly.'
  const managed = copies===1 ? '1 app uses a copy.' : copies+' apps use copies.'
  return <p className="muted">
    {linked ? direct : !copies && 'Edit the shared skill here.'}
    {copies > 0 && ' '+managed}
    {shared ? sync.enabled ? ' Applied edits sync with the workspace.' : ' Shared through Private sync.' :
      sync?.ready ? ' This file stays out of Private sync.' : ' Choose where it’s available.'}
  </p>
}

function localCells(skill:Skill,agents:ReturnType<typeof useDesk>['setup']['agents']): Cell[] {
  return agents.flatMap(agent=>{
    const copy = skill.copies.find(c=>c.app===agent.id)
    const selected = skill.apps.includes(agent.id)
    const applied = skill.appliedApps.includes(agent.id)
    if (!selected && !applied && !copy && (!agent.skills || !agent.enabled)) return []
    const state = copy?.status==='Shared link' ? 'linked' :
      copy?.status==='Managed copy' ? 'managed' :
      !copy || copy.status==='Planned' || copy.status==='Missing' ? 'absent' : 'conflict'
    return [{id:agent.id, name:agent.name,state,pending:applied!==selected}]
  })
}

function remoteCells(skill:string,computer:SkillComputer,pending:Set<string>): Cell[] {
  return computer.agents.filter(a=>Object.hasOwn(a.skills,skill))
    .map(a=>({id:a.id,name:a.name,state:a.skills[skill],pending:pending.has(a.id)}))
}

function AppButton({cell,active,choose}:{cell:Cell,active:boolean,choose:()=>void}) {
  const {state,pending} = cell
  const included = state==='linked' || state==='managed' || state==='readOnly'
  const Icon = pending ? Clock3 : state==='conflict' ? CircleAlert : included ? Check : Plus
  const label = pending ? 'Change pending' : state==='conflict' ? 'Check files' : included ? 'Available' : 'No copy'
  return <button className={included ? 'included' : ''} aria-current={active} title={cell.name+' · '+label}
    onClick={choose}>
    <span>{cell.name}</span><span className="sr">{label}</span><Icon size={16} aria-hidden="true"/>
  </button>
}

function LocalCopy({cell,skill,openFiles,reviewAction}:{cell:Cell,skill:Skill,openFiles:()=>void,reviewAction:ReactNode}) {
  const {info,setup,draft,reload,notify} = useDesk()
  const {act,busy,error} = useAction()
  const copy = skill.copies.find(c=>c.app===cell.id)
  const selected = skill.apps.includes(cell.id)
  const existing = cell.state==='linked'
  const blocked = cell.state==='conflict'
  const managed = cell.state==='managed'
  const agent = setup.agents.find(a=>a.id===cell.id)
  const duplicates = skill.copies.filter(c=>c.status==='Shared link' && c.app && skill.apps.includes(c.app))
  const canChange = !setup.readOnly && !duplicates.length && !existing && (selected || (!blocked && agent?.enabled))
  const save = (apps:string[]) => act(async () => {
    await draft.save()
    await call('linkSkill',{id:skill.id,apps,expected:skill.apps})
    await reload()
    notify('Private draft saved. Review changes to update apps.')
  })
  const action = blocked ? 'Draft unlink' :
    cell.pending ? selected ? 'Undo addition' : 'Undo removal' :
    selected ? 'Draft removal' : managed ? 'Keep this copy' : 'Add to draft'
  const description = existing ? 'This app reads the shared folder directly. SOPs leaves the existing link in place.' :
    blocked ? 'There’s a different copy or an unverified link here. Check the files before making changes.' :
    cell.pending ? selected ? 'This app will get a copy when you apply changes.' :
      managed ? 'This copy stays available until you apply its removal.' : 'Removal is in your draft.' :
    selected && !managed ? 'The managed copy is missing. Review changes to restore it, or draft its removal.' :
    managed && !selected ? 'This copy was skipped during removal. It is still here. Keep it or review changes to finish removing it.' :
    managed ? 'SOPs manages this copy. Removing it leaves the shared skill and your other apps alone.' :
    'Add a copy to your private draft. You’ll review the files before this app gets the skill.'
  return <div className="mini-stack">
    <h3>{cell.name} on this {info.platform}</h3>
    <p>{description}</p>
    {duplicates.length > 0 && <div className="mini-stack">
      <small>Clear duplicate selections first. Existing links for {duplicates.map(d=>d.location).join(', ')} stay in place.</small>
      {!setup.readOnly && <button className="button compact" disabled={busy}
        onClick={()=>save(skill.apps.filter(id=>!duplicates.some(c=>c.app===id)))}>Clear duplicate selections</button>}
    </div>}
    {canChange && <div className="row wrap">
      <button className="button compact" disabled={busy} onClick={()=>save(toggle(skill.apps,cell.id))}>{action}</button>
      {(cell.pending || copy?.status==='Missing' || (managed && !selected)) && reviewAction}
    </div>}
    {blocked ? <button className="link" onClick={openFiles}>Check file locations</button> :
      <details>
        <summary>Show file locations</summary>
        <div className="mini-stack">
          {copy ? <><strong>{copy.status}</strong><code>{copy.path}</code></> :
            agent?.skills && <><strong>{agent.name} skills folder</strong><code>{agent.skills}</code></>}
          <strong>Shared skill folder</strong><code>{skill.path}</code>
        </div>
      </details>}
    {error && <Alert>{error}</Alert>}
  </div>
}

function Container({children,close}:{children:ReactNode,close:()=>void}) {
  const [compact,setCompact] = useState(()=>window.matchMedia('(max-width: 66rem)').matches)
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(()=>{
    const media = window.matchMedia('(max-width: 66rem)')
    const resize = () => setCompact(media.matches)
    media.addEventListener('change',resize)
    return () => media.removeEventListener('change',resize)
  },[])
  useLayoutEffect(()=>{
    if (!compact || !ref.current) return
    const dialog = ref.current
    dialog.showModal()
    return () => dialog.close()
  },[compact])
  const props = {id:'skill-availability',className:'skill-availability', 'aria-label':'Where it’s available'}
  return compact ? <dialog {...props} ref={ref} onCancel={e=>{e.preventDefault();close()}}>{children}</dialog> :
    <aside {...props} onKeyDown={e=>{if(e.key==='Escape') close()}}>{children}</aside>
}

function reportedAt(unix:number | null) {
  if (!unix) return 'No report yet'
  const minutes = Math.max(0,Math.floor((Date.now()/1000-unix)/60))
  if (minutes < 1) return 'Just reported'
  if (minutes < 60) return 'Reported '+minutes+' min ago'
  return date(unix)
}

function RemoteScreen({computer,children,select,stale,otherCount}:{
  computer:SkillComputer,children:ReactNode,select:(id:string)=>void,stale:boolean,otherCount:number
}) {
  const {sync} = useDesk()
  return <div className="scope-computer">
    <div className={'scope-screen'+(stale?' old-report':'')} role="group" aria-label={computer.name}>
      {children}
    </div>
    <div className="desktop-base"/>
    {otherCount>1 ? <Select label="Compare with another computer" value={computer.device} onChange={select}>
      {sync.skills.data?.computers.map(c=><option key={c.device} value={c.device}>{c.name}</option>)}
    </Select> : <strong className="machine-name">{computer.name}</strong>}
    <small title={date(computer.updated)}>{computer.updated && stale?'Last known · ':''}{reportedAt(computer.updated)}</small>
  </div>
}

export function SkillAvailability({skill,copiesFor,close}:{skill:Skill,copiesFor?:string,close:()=>void}) {
  const {sync,setup,info,show,reload,review} = useDesk()
  const {data,device,refresh,error,busy,incoming} = sync.skills
  const [peer,setPeer] = useState('')
  const [selection,select] = useState<Selection>()
  const [,updateTime] = useState(0)
  const shared = !!setup.sync?.ready && setup.sync.files.includes(skillFile(skill.id))
  const others = data?.computers ?? []
  const computer = others.find(c=>c.device===peer) ?? others.find(c=>!c.stale && c.agents.some(a=>Object.hasOwn(a.skills,skill.id)))
    ?? others.find(c=>c.updated) ?? others[0]
  const local = localCells(skill,setup.agents)
  const pending = new Set(data?.requests.filter(r=>r.target===computer?.device && r.skill===skill.id && r.decision==='pending').map(r=>r.app))
  const remote = computer && shared ? remoteCells(skill.id,computer,pending) : []
  const stale = !!error || !!computer?.stale || !computer?.updated
  const here = 'this ' + info.platform
  const viewingRemote = selection?.device && selection.device===computer?.device
  const current = viewingRemote ? remote.find(c=>c.id===selection.app) : local.find(c=>!selection?.device && c.id===selection?.app)
  const requests = incoming.filter(r=>r.skill===skill.id)
  const selected = current ?? local.find(c=>c.id===requests[0]?.app)
    ?? local.find(c=>c.pending || c.state==='conflict') ?? local[0]
  const remoteSelected = current && viewingRemote
  const reviewingRequest = !remoteSelected && requests.some(r=>r.app===selected?.id)
  const settings = (type:'agents'|'skillSettings'|'cloud'|'review') => {
    if (window.matchMedia('(max-width: 66rem)').matches) close()
    if (type==='review') review('apply',copiesFor,skill.renameOrigin ? undefined : skill)
    else show({type})
  }

  useEffect(()=>{
    if (!device) return
    void refresh()
    const interval = window.setInterval(()=>updateTime(t=>t+1),30000)
    return () => window.clearInterval(interval)
  },[device,refresh])
  const check = useAction()
  const refreshAll = () => check.act(async()=>{
    await reload()
    await refresh(!!setup.cloud?.skillReporting)
  })
  const compare = (id:string) => {
    setPeer(id)
    select(undefined)
  }
  const unknown = !shared ? 'This skill isn’t shared through Private sync.' :
    !data?.supported ? 'This server doesn’t support reports yet.' :
    !computer?.updated ? 'Check Share skill availability on that computer.' :
    !data.ready ? 'Review the current version here first.' : 'No app status for this skill yet.'

  return <Container close={close}>
    <div className="row between skill-availability-title">
      <h2>Where it’s available</h2>
      <div className="row">
        <button className="icon-button" title="Refresh availability" aria-label="Refresh availability"
          onClick={refreshAll} disabled={busy || check.busy}><RefreshCw size={15}/></button>
        <button className="icon-button" onClick={close} aria-label="Hide availability"><X size={17}/></button>
      </div>
    </div>
    {requests.map(r=><IncomingRequest key={r.id} request={r}/>)}
    <div className={'scope-computers'+(computer?'':' single')}>
      <div className="scope-computer">
        <div className="scope-screen" role="group" aria-label={'This '+info.platform}>
          {local.length ? local.map(cell=><AppButton key={cell.id} cell={cell}
            active={!remoteSelected && cell.id===selected?.id} choose={()=>select({device:'',app:cell.id})}/>) :
            <div className="no-report"><strong>No connected apps</strong>
              <button className="link" onClick={()=>settings('agents')}>Connect an app</button></div>}
        </div>
        <div className="laptop-base"/>
        <strong className="machine-name">This {info.platform}</strong>
        <small>Checked locally</small>
      </div>
      {computer && <RemoteScreen computer={computer} select={compare} otherCount={others.length} stale={stale}>
        {remote.length ? remote.map(cell=><AppButton key={cell.id} cell={cell}
          active={!!remoteSelected && cell.id===selected?.id}
          choose={()=>{setPeer(computer.device); select({device:computer.device,app:cell.id})}}/>) :
          <div className="no-report"><strong>{shared?'Unknown':'Not shared'}</strong><small>{unknown}</small></div>}
      </RemoteScreen>}
    </div>
    {selected && !reviewingRequest && <div className="skill-detail" aria-live="polite">
      {remoteSelected && computer ?
        <RemoteCopy key={computer.device+selected.id} skill={skill.id} app={selected.id} name={selected.name}
          computer={computer} state={selected.state} stale={stale}/> :
        <LocalCopy key={selected.id} cell={selected} skill={skill} openFiles={()=>settings('skillSettings')}
          reviewAction={<button className="link" onClick={()=>settings('review')}>
            {copiesFor ? 'Review skill copies' : 'Review changes'}
          </button>}/>}
    </div>}
    {busy && <small role="status">Checking other computers…</small>}
    {(error || check.error) && <Alert>{error || check.error}</Alert>}
    <div className="skill-options mini-stack">
      {!setup.readOnly && !skill.renameOrigin && <button className="button compact" onClick={()=>settings('review')}>Choose agents</button>}
      {local.length>0 && <button className="link" onClick={()=>settings('agents')}>Manage connected apps</button>}
      <button className="link" onClick={()=>settings('cloud')}>
        {!device ? 'Connect another computer…' : !shared ? 'Choose files to share…' :
          !setup.cloud?.skillReporting ? 'Share availability on '+here+'…' : 'Private sync settings'}
      </button>
    </div>
  </Container>
}
