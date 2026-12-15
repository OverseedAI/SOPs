import { useState } from 'react'
import { ArrowRight, ChevronRight, Monitor, RefreshCw } from 'lucide-react'
import { call, date, shared } from './api'
import { useDesk } from './desk'
import { Dialog, useAction, useLoad } from './components/Controls'

export function Computers() {
  const {info, setup,show,reload,flow,notify,review,pageTo,target} = useDesk()
  const [chosen,choose] = useState('')
  const [leaving,setLeaving] = useState(false)
  const [git,setGit] = useState(false)
  const {act,error,busy} = useAction()
  const {data:applied} = useLoad(()=>call('document',{id:shared}),[])
  const selected = info.computers.find(c=>c.id===chosen)
  const local = chosen === 'here'
  const close = () => {
    if (chosen) {choose('');setLeaving(false)}
    else show()
  }
  const refresh = () => act(async () => {
    if (selected) await call('refresh',{id:selected.id})
    await reload()
    notify(selected ? 'Checked with '+selected.name+'.' : 'Checked the files on this computer.')
  })
  const connected = setup.agents.filter(a => a.enabled)
  const matches = connected.filter(a=>a.verified).length
  return <Dialog title={selected?.name ?? (local ? setup.name : 'Computers')} close={close} error={error}
    intro={chosen ? undefined : 'Every computer reviews its own changes. Sharing never gives remote control.'}
    actions={<>
      <button className="button" onClick={close}>{chosen ? 'Back' : 'Done'}</button>
      {local && <button className="button primary" onClick={refresh} disabled={busy}>Check now</button>}
      {!chosen && <button className="button primary" onClick={()=>flow({type:'invite'})} disabled={!applied?.disk}>Add a computer</button>}
      {selected?.sending && <button className="button primary" onClick={()=>show({type:'publish',id:selected.id})}>Review and publish</button>}
      {selected?.incoming && <button className="button primary" onClick={()=>flow({type:'incoming',id:selected.id})}>Review update</button>}
    </>}>
    {!chosen && <>
      <div className="boxed">
        <button className="item" onClick={()=>choose('here')}>
          <Monitor size={20}/>
          <span className="grow"><strong>{setup.name} · This {info.platform}</strong>
            <small>{connected.length ? matches+' of '+connected.length+' files match the last apply' : 'No apps connected yet'}</small></span>
          <ChevronRight size={16}/>
        </button>
        {info.computers.map(c=><button key={c.id} className="item" onClick={()=>choose(c.id)}>
          <Monitor size={20}/><span className="grow"><strong>{c.name}</strong><small>{c.status} · Last contact {date(c.lastContact)}</small></span>
          <ChevronRight size={16}/>
        </button>)}
        {setup.hosts.filter(h=>h!==setup.host).map(h=><button className="item" key={h} onClick={()=>{
          target(setup.agents[0].id,h);show();pageTo('preview')
        }}><Monitor size={20}/><span className="grow"><strong>{h}</strong><small>Setup folder · Installation unknown</small></span>
          <span className="link">Preview</span></button>)}
      </div>
      {!applied?.disk && <div className="note-box">Apply your first shared instructions here before inviting a computer.
        <div><button className="link" onClick={()=>review()}>Review changes <ArrowRight size={15}/></button></div>
      </div>}
      <button className="link" onClick={()=>flow({type:'join'})}>Join another computer</button>
      {setup.hasRepo && <>
        <hr/>
        <details open={setup.git}><summary>Private repository</summary>
          <div className="stack">
            <code>{setup.root}</code>
            <p>Only enable Git for a private repository you trust. Publishing contacts its configured remote and shares the reviewed source files.</p>
            {setup.git ? <>
              <div className="row wrap">
                <button className="button" onClick={()=>review('update')}>Update from remote</button>
                <button className="button" onClick={()=>review('publish')}>Review and publish</button>
                <button className="link" onClick={()=>act(async () => {await call('setGit',{enabled:false});await reload()})}>Turn off Git</button>
              </div>
              {setup.pendingPush && <button className="link" onClick={()=>act(async () => {
                if (setup.pendingPush) await call('retry',{commit:setup.pendingPush})
                await reload();notify('Published the saved commit.')
              })}>Retry push · {setup.pendingPush.slice(0,9)}</button>}
            </> : <>
              <label className="check"><input type="checkbox" checked={git} onChange={e=>setGit(e.target.checked)}/>I trust this folder and its Git configuration.</label>
              <button className="button" disabled={!git || busy} onClick={()=>act(async () => {
                await call('setGit',{enabled:true});await reload()
              })}>Connect Git</button>
            </>}
          </div>
        </details>
      </>}
    </>}
    {local && <>
      <p>Local files · {setup.lastRevision ? 'Last apply '+setup.lastRevision.slice(0,9) : 'No verified revision yet'}</p>
      {!!connected.length && <div className="boxed">
        {connected.map(a=><div className="item" key={a.id}><div>
          <strong>{a.name}</strong><small>{a.verified ? 'Matches last apply' : a.managed ? 'External edit detected' : 'Unverified'} · {date(a.at)}</small>
          <code>{a.output}</code>
        </div><button className="link" onClick={()=>{target(a.id,setup.host);show();pageTo('preview')}}>Preview</button></div>)}
      </div>}
      {connected.some(a=>!a.verified) && <button className="link" onClick={()=>review()}>Review and repair files</button>}
      <button className="link" onClick={()=>show({type:'agents'})}>Choose connected apps</button>
    </>}
    {selected && <>
      <div className="note-box">
        <strong>{selected.status}</strong>
        <p>Nearby · {selected.sending ? 'Receives published updates while both apps are open' : 'Provides updates for local review'}</p>
        <p className="hint">Last contact · {date(selected.lastContact)}</p>
      </div>
      <div><h3>Published revision</h3><code>{selected.expected.slice(0,12)}</code></div>
      <div><h3>Last verified</h3><code>{selected.verified?.slice(0,12) || 'Unknown'} · {date(selected.checked)}</code></div>
      <div className="mini-stack"><h3>Approved files</h3>
        {selected.files.map(f=><code key={f}>{f}</code>)}
      </div>
      {!selected.sending && <button className="button" disabled={busy} onClick={refresh}><RefreshCw size={15}/>Check for updates</button>}
      {leaving ? <div className="stack note-box">
        Disconnecting stops future transfers. Both computers keep the files they’ve already applied.
        <button className="button danger" disabled={busy} onClick={()=>act(async () => {
          await call('disconnect',{id:selected.id})
          await reload()
          close()
        })}>Disconnect {selected.name}</button>
      </div> : <button className="link danger" onClick={()=>setLeaving(true)}>Disconnect…</button>}
    </>}
  </Dialog>
}

export function Publish({id}: {id:string}) {
  const {info,show,reload,notify} = useDesk()
  const computer = info.computers.find(c=>c.id===id)
  const {data,error} = useLoad(()=>call('nextEdition',{id}),[id])
  const {act,busy,error:issue} = useAction()
  const close = () => show({type:'computers'})
  return <Dialog title={'Publish to '+computer?.name+'?'} close={close} error={error || issue}
    intro="Only the applied versions below will be offered. The other computer approves updates locally."
    actions={<>
      <button className="button" onClick={close}>Back</button>
      <button className="button primary" disabled={!data || !!error || busy || computer?.expected===data.revision} onClick={()=>act(async () => {
        if (!data) return
        await call('publish',{id,revision:data.revision})
        await reload()
        show()
        notify('Published for '+computer?.name+'. Waiting for its next check-in.')
      })}>Publish change</button>
    </>}>
    {data && Object.entries(data.files).map(([path,text])=><details key={path} open>
      <summary><code>{path}</code></summary><pre className="file-view">{text}</pre>
    </details>)}
    {data && computer?.expected === data.revision && <p className="note-box">This is already the published version. Apply local drafts first to share new changes.</p>}
  </Dialog>
}
