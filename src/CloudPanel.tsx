import { useState } from 'react'
import { ChevronRight, History, KeyRound, LockKeyhole, Monitor, RefreshCw, UserPlus } from 'lucide-react'
import { call, date, type CloudStatus, type CloudVersion, type Invitation } from './api'
import { useDesk } from './desk'
import { Alert, Dialog, Success, useAction, useLoad } from './components/Controls'
import { CloudConnect } from './CloudConnect'
import { PublishFiles, PublishReview, ReadFiles } from './CloudPublish'

type Screen = 'overview' | 'publish' | 'history' | 'access' | 'disconnect' | 'invite' | 'recovery'
type Props = {status: CloudStatus, back: () => void}

export function CloudPanel({publish}: {publish?: boolean}) {
  const {setup, reload, show, flow, sync} = useDesk()
  const connection = setup.cloud
  const preferences = setup.sync
  const operation = useAction()
  const [screen, go] = useState<Screen>(publish ? 'publish' : 'overview')
  const [result, setResult] = useState('')
  const {data: status, busy, error, refresh} = useLoad(async () => {
    if (!connection || connection.pending) return null
    await reload()
    return call('cloudStatus')
  }, [connection?.device,connection?.pending,connection?.applied])
  const close = () => { if (!operation.busy) show() }
  const back = () => {go('overview'); setResult(''); refresh()}
  const published = async (version: number) => {
    await reload()
    back()
    setResult('Published version '+version+'. Computers with automatic sync can pick it up now.')
  }
  if (!connection || connection.pending) return <CloudConnect initialName={setup.name} start={false} pending={!!connection}
    close={()=>{close(); void reload().catch(()=>undefined)}}
    ready={async()=>{await reload(); setResult('Connected. No instructions changed.')}}/>
  if (screen==='disconnect') return <Disconnect status={status ?? undefined} back={back}/>
  if (status && !busy && !error) {
    if (screen==='publish') return <PublishFiles status={status} back={back} done={published}/>
    if (screen==='history') return <VersionHistory status={status} back={back} done={published}/>
    if (screen==='access') return <Access status={status} back={back} go={go}/>
    if (screen==='invite' || screen==='recovery') return <SaveInvite recovery={screen==='recovery'} back={back}/>
  }
  const incoming = !!status?.head && (status.head > (status.applied ?? 0) || (preferences?.enabled && !preferences.ready))
  const automatic = !!preferences?.enabled
  const waiting = busy || sync.running || operation.busy
  const toggle = () => operation.act(async () => {
    const next = await call('cloudAutomatic', {device:connection.device, enabled:!automatic})
    await reload()
    setResult(next.enabled ? 'Automatic sync is on.' : 'Automatic sync is off. Saved edits stay here until you publish them.')
  })
  const setReporting = (enabled:boolean) => operation.act(async () => {
    setResult('')
    try {
      await call('skillReporting',{device:connection.device,enabled})
      setResult(enabled ? 'This computer is reporting skill availability.' : 'This computer’s report and requests were withdrawn.')
      await sync.skills.refresh()
    } finally {
      await reload()
    }
  })
  const check = () => operation.act(async () => {
    setResult('')
    if (automatic && preferences.ready) {
      const report = await sync.run()
      if (report && report.state !== 'review') setResult(report.message)
    }
    refresh()
  })
  const apps = setup.agents.filter(app=>preferences?.targets.includes(app.id)).map(app=>app.name)
  const review = status && sync.needsReview && sync.report?.head === status.head
  const routine = automatic && preferences.ready && !incoming && !review
  const synced = routine && !preferences.queued && !sync.error && !sync.running
  return <Dialog title="Private sync" close={close}
    error={operation.error}
    actions={<>
      {routine && status && !error && <button className="link" disabled={waiting} onClick={()=>go('publish')}>Change shared files</button>}
      <span className="grow"/>
      <button className={routine ? 'button primary' : 'button'} disabled={operation.busy} onClick={close}>Done</button>
      {!routine && status && !waiting && !error && (incoming ?
        <button className="button primary" onClick={()=>flow({type:'cloudIncoming',version:status.head})}>Review update</button> :
        <button className="button primary" onClick={()=>go('publish')}>{status.head?'Review and publish':'Publish first version'}</button>)}
    </>}>
    {result && <Success>{result}</Success>}
    {preferences && <div className="mini-stack">
      <label className="check">
        <input type="checkbox" checked={automatic} disabled={operation.busy || sync.running} onChange={toggle}/>
        <span><strong>Automatic sync</strong><small>{!automatic ? 'Publish and review each version yourself on this computer.' :
          !preferences.ready ? 'Review a version here first. Then SOPs syncs approved files while the app is open.' :
          'While open, SOPs shares approved saves and applies updates. Private drafts stay here. Conflicts wait for review.'}</small></span>
      </label>
      {connection.withdrawingSkillReport ? <div className="mini-stack">
        <small>Reporting is off here. The last report and requests still need to be withdrawn.</small>
        <button className="link" disabled={waiting} onClick={()=>setReporting(false)}>Retry withdrawal</button>
      </div> : (connection.skillReporting || status?.skills && preferences.ready && preferences.files.some(p=>p.startsWith('shared/skills/') && p.endsWith('/SKILL.md'))) &&
        <label className="check">
          <input type="checkbox" checked={connection.skillReporting} disabled={waiting} onChange={e=>setReporting(e.target.checked)}/>
          <span><strong>Share skill availability</strong><small>
            Share app names and the status of skills already shared with this workspace. {automatic ?
              'Reports refresh with automatic sync.' : 'Refresh reports manually in Skills.'}
            {connection.skillReporting && ' Turning this off withdraws this computer’s report and requests.'}
          </small></span>
        </label>}
      {automatic && preferences.ready && <details>
        <summary>{preferences.files.length} shared {preferences.files.length === 1 ? 'file' : 'files'} · {apps.length ? apps.join(', ') : 'Setup files only'}</summary>
        {preferences.files.map(path=><div key={path}><code>{path}</code></div>)}
        {status && !waiting && !error && <button className="link" onClick={()=>flow({type:'cloudIncoming',version:status.head})}>Review files and choose apps</button>}
      </details>}
      {preferences.queued && <small role="status">Saved changes are waiting to sync. Turning sync off cancels the upload and keeps your files.</small>}
    </div>}
    {busy && <div role="status">Checking for new versions…</div>}
    {error && <>
      <Alert>{error}</Alert>
      <div className="row between wrap"><button className="link" onClick={()=>go('disconnect')}>Connection options</button>
        <button className="button" disabled={waiting} onClick={check}>Try again</button></div>
    </>}
    {status && !busy && !error && <>
      {review && <Alert>{sync.report?.message}</Alert>}
      {review && !incoming && <button className="link" onClick={()=>flow({type:'cloudIncoming',version:status.head})}>Compare with the shared version</button>}
      {sync.error && <Alert>{sync.error}</Alert>}
      <div className="row between wrap">
        <div className="grow"><h3>{!status.head ? 'Ready to share' : incoming ? 'Version '+status.head+' is ready to review' :
          synced ? 'Up to date · Version '+status.head : 'Latest shared version · '+status.head}</h3>
          {!synced && <p className="muted">{!status.head ? 'Publish your shared instructions when you’re ready.' : status.applied
            ? 'Last matched on this computer · Version '+status.applied : 'No version applied here yet.'}</p>}
        </div>
        <button className="button compact" disabled={waiting} onClick={check}><RefreshCw size={14}/>{sync.running ? 'Syncing…' : automatic && preferences.ready ? 'Sync now' : 'Check now'}</button>
      </div>
      <div className="boxed">
        {!!status.head && <button className="item" onClick={()=>go('history')}><History size={19}/><span className="grow"><strong>Version history</strong>
          <small>Read or restore a previous version</small></span><ChevronRight size={16}/></button>}
        <button className="item" onClick={()=>go('access')}><Monitor size={19}/><span className="grow">
          <strong>Computers and access</strong><small>{status.devices.length} connected{status.owner ? ' · Owner settings and recovery' : ''}</small>
        </span><ChevronRight size={16}/></button>
        {status.owner && <button className="item" onClick={()=>go('invite')}><UserPlus size={19}/>
          <span className="grow"><strong>Invite a computer</strong><small>Save a single-use invitation</small></span><ChevronRight size={16}/></button>}
      </div>
      {status.owner && !status.invites.some(i=>i.recovery) && !status.devices.some(d=>d.owner && d.device!==status.device) &&
        <div className="row top"><KeyRound size={16} className="green"/>
          <div className="grow mini-stack"><button className="link" onClick={()=>go('recovery')}>Save a recovery file</button>
            <small>This is the only owner computer. Keep access if you lose it.</small>
          </div>
        </div>}
      {incoming && <button className="link" onClick={()=>go('publish')}>Review what’s on this computer for publication</button>}
      <div className="row top"><LockKeyhole size={16} className="green"/>
        <div className="grow mini-stack"><small>End-to-end encrypted · {new URL(status.origin).host}</small>
          <small>Only published versions are shared. Drafts and local backups stay here.</small></div>
      </div>
    </>}
  </Dialog>
}

const noFiles: string[] = []

function VersionHistory({status, back, done}: Props & {done: (version: number) => Promise<void>}) {
  const {flow} = useDesk()
  const [pages, setPages] = useState<number[]>([])
  const [selected, setSelected] = useState<CloudVersion>()
  const [restore, setRestore] = useState(false)
  const {data, error, busy, refresh} = useLoad(()=>call('cloudHistory',{before: pages.at(-1)}),[pages])
  const detail = useLoad(async()=>selected ? {version:selected.version, edition:await call('cloudVersion',{version:selected.version})} : null,[selected])
  const edition = detail.data?.version===selected?.version ? detail.data?.edition : undefined
  const close = () => selected ? setSelected(undefined) : back()
  if (selected && restore) return <PublishReview status={status} selected={noFiles} restore={selected.version} back={()=>setRestore(false)} done={done}/>
  const current = selected?.version===status.head
  const author = (device:string) => status.devices.find(d=>d.device===device)?.name ?? 'Former computer'
  return <Dialog title={selected ? 'Version '+selected.version : 'Version history'} close={close}
    wide={!!selected} error={selected ? detail.error : error}
    actions={<>
      <button className="button" onClick={close}>Back</button>
      {selected && edition && !detail.busy && !detail.error && (current ?
        <button className="button primary" onClick={()=>flow({type:'cloudIncoming',version:selected.version})}>Review for this computer</button> :
        <button className="button primary" onClick={()=>setRestore(true)}>Review restore</button>)}
    </>}>
    {selected ? <>
      <p className="muted">{date(selected.created)} · {author(selected.device)}</p>
      {detail.busy ? <p role="status">Opening this version…</p> : detail.error ? <button className="link" onClick={detail.refresh}>Try again</button> :
        edition && <ReadFiles edition={edition}/>}
    </> : <>
      {busy ? <p role="status">Loading versions…</p> : error ? <button className="link" onClick={refresh}>Try again</button> :
        <div className="boxed">{data?.map(v=><button className="item" key={v.version} onClick={()=>setSelected(v)}>
          <span className="grow"><strong>Version {v.version}{v.version===status.head && ' · Latest'}</strong>
            <small>{date(v.created)} · {author(v.device)}</small></span><ChevronRight size={16}/>
        </button>)}</div>}
      <div className="row wrap between">
        {!!pages.length && <button className="link" onClick={()=>setPages(pages.slice(0,-1))}>Newer versions</button>}
        {data && !busy && (data.at(-1)?.version ?? 0)>1 &&
          <button className="link" onClick={()=>setPages([...pages,data[data.length-1].version])}>Older versions</button>}
      </div>
    </>}
  </Dialog>
}

function SaveInvite({recovery, back}: {recovery: boolean, back: () => void}) {
  const {busy, error, act} = useAction()
  const [saved, setSaved] = useState<{path:string,invite:Invitation}>()
  const save = () => act(async () => {
    const file = await call('cloudInvite',{recovery})
    if (file) setSaved(file)
  })
  const close = () => {if (!busy) back()}
  return <Dialog title={recovery ? 'Owner recovery file' : 'Invite a computer'} close={close} error={error}
    actions={<>
      <button className="button" onClick={close} disabled={busy}>{saved ? 'Done' : 'Back'}</button>
      {!saved && <button className="button primary" disabled={busy} onClick={save}>{busy ? 'Saving…' : recovery ? 'Save recovery file…' : 'Save invitation…'}</button>}
    </>}>
    {saved ? <>
      <Success>{recovery ? 'Keep this file safe and separate from your computer.' : 'Transfer this file privately to the other computer.'}</Success>
      <code>{saved.path}</code>
      <p>On the other computer, choose <strong>Open a private invitation</strong> on the welcome screen or <strong>Manage → Private sync</strong>. Open the file and check the server address.</p>
      <strong>One use · Expires {date(saved.invite.expires)}</strong>
    </> : <>
      <p>{recovery ? 'If you lose this computer, use this file to add another owner. Store it somewhere private and separate. Replace it before it expires in one year.' :
        'This invitation lasts 15 minutes. Open it once on another computer, even on a different network.'}</p>
      <div className="note-box stack"><strong>Anyone with the file can {recovery ? 'become an owner' : 'join this workspace'}.</strong>
        <p>They can read every published version and publish changes. {recovery && 'Owners can also invite and disconnect computers. '}Their changes can update approved apps automatically.</p></div>
    </>}
  </Dialog>
}

type Removal = {id: string, name: string, invitation: boolean}

function Access({status,back,go}: Props & {go: (screen:Screen) => void}) {
  const [remove,setRemove] = useState<Removal>()
  const {act,error,busy,setError} = useAction()
  const recovery = status.invites.find(i => i.recovery)
  const close = () => {if (!busy) {setError(''); if (remove) setRemove(undefined); else back()}}
  if (remove) return <Dialog title={remove.invitation ? 'Cancel '+remove.name+'?' : 'Remove '+remove.name+'?'} close={close} error={error}
    actions={<>
      <button className="button" disabled={busy} onClick={close}>Back</button>
      <button className="button danger" disabled={busy} onClick={()=>act(async()=>{
        await call('cloudRevoke',{id:remove.id,invitation:remove.invitation})
        back()
      })}>{remove.invitation ? 'Cancel access' : 'Remove computer'}</button>
    </>}>
    <p>{remove.invitation ? 'Anyone with this unused file will lose the ability to join with it.' :
      'This computer will lose access to private sync. Files and keys it already received stay on that computer.'}</p>
    <code>{remove.id}</code>
  </Dialog>
  return <Dialog title="Computers and access" close={close} actions={<button className="button" onClick={close}>Back</button>}>
    <div className="boxed">{status.devices.map(d=><div className="item" key={d.device}>
      <div className="grow"><strong>{d.name}{d.device===status.device && ' · This computer'}</strong>
        <small>{d.owner ? 'Owner' : 'Can read and publish'} · {d.device.slice(0,8)}</small></div>
      {status.owner && d.device!==status.device && <button className="link danger" onClick={()=>setRemove({id:d.device,name:d.name,invitation:false})}>Remove…</button>}
    </div>)}</div>
    {status.owner && <div className="row wrap">
      <button className="button" onClick={()=>go('invite')}><UserPlus size={15}/>Invite a computer</button>
      {!recovery && <button className="button" onClick={()=>go('recovery')}><KeyRound size={15}/>Save recovery file</button>}
    </div>}
    {!!status.invites.length && <div className="mini-stack">
      <h3>Unused files</h3>
      <div className="boxed">{status.invites.map(i=><div key={i.id} className="item">
        <div className="grow"><strong>{i.recovery ? 'Owner recovery' : 'Invitation'}</strong><small>Expires {date(i.expires)} · {i.id.slice(0,8)}</small></div>
        <button className="link" onClick={()=>setRemove({id:i.id,name:i.recovery?'recovery file':'invitation',invitation:true})}>Cancel…</button>
      </div>)}</div></div>}
    {status.owner && !recovery && <small>A recovery file lets you regain access if you lose your only owner computer. The server cannot recover your key.</small>}
    <button className="link" onClick={()=>go('disconnect')}>Disconnect this computer…</button>
  </Dialog>
}

function Disconnect({status,back}: {status?:CloudStatus,back:()=>void}) {
  const {reload,show,notify} = useDesk()
  const {act,error,busy} = useAction()
  const [forget,setForget] = useState(false)
  const last = status?.owner && !status.devices.some(d=>d.owner && d.device!==status.device)
  const close = () => { if (!busy) back() }
  return <Dialog title={forget ? 'Forget this connection?' : 'Disconnect this computer?'} close={close} error={error}
    actions={<>
      <button className="button" disabled={busy} onClick={close}>Back</button>
      {!last && <button className="button danger" disabled={busy} onClick={()=>act(async()=>{
        await call('cloudLeave',{forget})
        await reload()
        show()
        notify('Private sync disconnected. Local files are unchanged.')
      })}>{forget ? 'Forget connection' : 'Disconnect'}</button>}
    </>}>
    {last ? <p>This is the only owner. Use a recovery file to connect another owner before disconnecting.</p> :
      <p>This removes private sync credentials here. Your instructions, private edits, backups and published history stay in place.</p>}
    {!status && <label className="check"><input type="checkbox" checked={forget} onChange={()=>setForget(!forget)}/>
      <span>Forget the keys here without contacting the server.
        <small>Only use this after removal or with a recovery file. Server access may remain active. Losing your last key permanently locks you out.</small></span>
    </label>}
  </Dialog>
}
