import { useState } from 'react'
import { ChevronRight, FolderOpen, Plus } from 'lucide-react'
import { call, date, policy, type Agent, type AppStatus, type Receipt } from './api'
import { useDesk } from './desk'
import { Dialog, Select, useAction, useLoad } from './components/Controls'
import { FileChange } from './components/Diff'
import { Capture, Conflict, Drafts, SearchPanel, Audience } from './Editing'
import { SwitchSkill } from './components/SkillControls'
import { ReviewPanel } from './ReviewPanel'
import { SkillPanel } from './Skills'
import { CloudPanel } from './CloudPanel'
import { Computers, Publish } from './Computers'

export function Panels() {
  const {panel} = useDesk()
  if (!panel) return null
  switch (panel.type) {
    case 'switchSkill': return <SwitchSkill skill={panel.skill}/>
    case 'review': return <ReviewPanel skill={panel.skill} action={panel.action} receipt={panel.receipt} copiesFor={panel.copiesFor}/>
    case 'agents': return <Agents/>
    case 'cloud': return <CloudPanel publish={panel.publish}/>
    case 'computers': return <Computers/>
    case 'history': return <History/>
    case 'diagnostics': return <Diagnostics/>
    case 'search': return <SearchPanel/>
    case 'move': return <Capture moving/>
    case 'capture': return <Capture moving={false}/>
    case 'audience': return <Audience/>
    case 'conflict': return <Conflict/>
    case 'manageDrafts': return <Drafts/>
    case 'githubSkill':
    case 'newSkill':
    case 'skillSettings': return <SkillPanel/>
    case 'publish': return <Publish id={panel.id}/>
  }
}

function appDescription(agent:AppStatus) {
  if (agent.problem) return agent.problem
  if (agent.managed && !agent.verified) return 'File changed outside SOPs'
  if (agent.enabled && agent.verified) return 'Connected · matches last applied copy'
  if (agent.exists && !agent.managed) return 'Personal instructions found · review before replacing'
  if (agent.enabled) return 'Connected · ready to review'
  if (agent.installed) return 'App folder detected'
  return 'No app folder found'
}

function Agents() {
  const {setup,show,info,reload,review} = useDesk()
  const [edit,setEdit] = useState<Agent>()
  const {busy,error,act} = useAction()
  const [more,setMore] = useState(false)
  const displayed = setup.agents.filter(a=>a.installed || a.enabled || !a.builtin || ['codex','claude'].includes(a.id))
  const visible = more ? setup.agents : displayed
  const close = () => show()
  const connect = (agent:Agent) => act(async () => {
    if (edit?.id === '' && setup.agents.some(other => other.id === agent.id)) {
      throw new Error('An app already uses this name. Choose a different name or edit its existing connection.')
    }
    await call('setAgent',{agent})
    setEdit(undefined)
    await reload()
  })
  const newApp:Agent = {id:'',name:'',output:'',skills:null,builtin:false,enabled:true,createDirs:false}
  if (edit) {
    const adding = !setup.agents.some(a=>a.id===edit.id)
    const pick = (field:'output'|'skills',kind:'file'|'folder'|'destination') => act(async () => {
      const path = await call('pick',{kind})
      if(path) setEdit({...edit,[field]:path})
    })
    return <Dialog title={edit.builtin ? edit.name : adding ? 'Add another app' : 'Edit app'} close={()=>setEdit(undefined)} error={error}
      actions={<><button className="button" onClick={()=>setEdit(undefined)}>Cancel</button>
        <button className="button primary" disabled={!edit.name.trim() || !edit.output || busy}
          onClick={()=>connect({...edit,id:edit.id || edit.name.toLowerCase().replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'')})}>Save connection</button></>}>
      {!edit.builtin && <label className="field">App name
        <input data-focus maxLength={48} value={edit.name} onChange={e=>setEdit({...edit,name:e.target.value})}/>
      </label>}
      <div className="stack">
        <div><h3>Instructions file</h3><code>{edit.output || 'Choose a Markdown file the app can read.'}</code></div>
        {!edit.builtin && <div className="row wrap">
          <button className="button" onClick={()=>pick('output','file')}>Choose file…</button>
          <button className="button" onClick={()=>pick('output','destination')}>Choose a new location…</button>
        </div>}
        <div><h3>Skills folder</h3><code>{edit.skills || 'No skills folder selected'}</code></div>
        {!edit.builtin && <div className="row wrap">
          <button className="button" onClick={()=>pick('skills','folder')}><FolderOpen size={16}/>Choose folder…</button>
          {edit.skills && <button className="link" onClick={()=>setEdit({...edit,skills:null})}>Clear</button>}
        </div>}
      </div>
      <label className="check"><input type="checkbox" checked={edit.enabled} onChange={e=>setEdit({...edit,enabled:e.target.checked})}/>
        Include this app when reviewing changes</label>
      <label className="check"><input type="checkbox" checked={edit.createDirs} onChange={e=>setEdit({...edit,createDirs:e.target.checked})}/>
        Create missing folders when I apply</label>
      <p className="note-box">Saving the connection leaves files untouched. Check that your app reads the selected file.</p>
      {!adding && !edit.builtin && <button className="link danger" onClick={()=>act(async () => {
        await call('removeAgent',{id:edit.id})
        setEdit(undefined)
        await reload()
      })}>Remove connection and keep files</button>}
    </Dialog>
  }
  return <Dialog title="Connected apps" close={close} error={error}
    intro={'Choose which instruction files to manage on this ' + info.platform + '. Existing files stay untouched until you review changes.'}
    actions={<><button className="button" onClick={close}>Done</button>
      <button className="button primary" disabled={busy} onClick={()=>review()}>Review changes</button></>}>
    <div className="boxed">
      {visible.map(a=><div key={a.id} className="item">
        <label className="check grow">
          <input type="checkbox" disabled={busy || !!a.problem && !a.enabled} checked={a.enabled}
            onChange={e=>connect({...a,enabled:e.target.checked, createDirs:a.createDirs || !a.installed})}/>
          <span><strong>{a.name}</strong><small>{appDescription(a)}</small><code>{a.output}</code></span>
        </label>
        <button aria-label={'Edit '+a.name+' connection'} className="icon-button" onClick={()=>setEdit(a)}><ChevronRight size={17}/></button>
      </div>)}
    </div>
    <div className="row between wrap">
      {displayed.length < setup.agents.length && <button className="link" onClick={()=>setMore(!more)}>{more?'Show fewer apps':'All supported apps'}</button>}
      <button className="link" onClick={()=>setEdit(newApp)}><Plus size={16}/>Add another app</button>
    </div>
    <p className="hint">If an app doesn’t read Markdown files, use Export a copy from the document menu.</p>
  </Dialog>
}

function History() {
  const {show} = useDesk()
  const [selected,select] = useState<Receipt>()
  const {data,error,busy} = useLoad(()=>call('history'),[])
  const item = useLoad(async () => selected ? call('backup',{id:selected.id}) : [],[selected])
  const back = () => selected ? select(undefined) : show()
  return <Dialog title={selected ? 'Saved changes' : 'History and recovery'} close={back} error={error || item.error} wide={!!selected}
    intro="SOPs stores these recovery copies only on this computer."
    actions={<>
      <button className="button" onClick={back}>{selected ? 'Back' : 'Done'}</button>
      {selected && (selected.paths.length > 0 || selected.links.length > 0) && <button className="button primary" onClick={()=>show({type:'review',action:'restore',receipt:selected.id})}>Review restore</button>}
    </>}>
    {!busy && !data?.length && <p>No changes have been applied yet.</p>}
    {!selected && !!data?.length && <div className="boxed">{data.map(r=>
      <button key={r.id} className="item" onClick={()=>select(r)}>
        <span><strong>{date(r.at)} · {r.paths.length} {r.paths.length === 1 ? 'file' : 'files'}</strong>
        <small>{r.links.length > 0 && 'Skill copy settings changed. '}{r.result}</small></span><ChevronRight size={16}/>
      </button>)}</div>}
    {selected && <><div className="note-box"><h3>{date(selected.at)}</h3><p>{selected.result}</p>
      <code>{selected.commit ? 'Commit ' + selected.commit.slice(0,10) : 'Revision ' + selected.revision.slice(0,10)}</code></div>
      {selected.links.map(link => <p key={link.skill}>{link.skill} · {link.before.join(', ') || 'No apps'} → {link.after.join(', ') || 'No apps'}</p>)}
      {!item.busy && item.data?.map(c=><FileChange key={c.path} change={c}/>)}
    </>}
  </Dialog>
}

function Diagnostics() {
  const {show,setup,source,notify,info} = useDesk()
  const {data,error,setData} = useLoad(()=>call('diagnostics',{capture:false}),[])
  const action = useAction()
  const [prior,setPrior] = useState('0')
  const old = data?.snapshots[Number(prior)]
  return <Dialog title="Memory and settings" close={()=>show()} wide error={error || action.error}
    intro="SOPs checks known settings without reading memory contents. Disabling automatic memory leaves conversation history intact."
    actions={<button className="button" onClick={()=>show()}>Done</button>}>
    {data && <>
      <div className="row between wrap">
        <div><h3>{data.current.name}</h3><small>{date(data.current.at)}</small></div>
        <button className="button" disabled={action.busy} onClick={()=>action.act(async () => {
          setData(await call('diagnostics',{capture:true}));setPrior('0')
        })}>Save local snapshot</button>
      </div>
      {old && <label className="row wrap">Compare with
        <Select label="Saved snapshot" value={prior} onChange={setPrior}>
          {data.snapshots.map((snap,i)=><option key={i} value={String(i)}>{snap.name} · {date(snap.at)}</option>)}
        </Select>
      </label>}
      <div className="boxed">
        {Object.entries(data.current.apps).map(([name,fields])=><div key={name} className="item">
          <div><strong>{name}</strong><small>{fields.Instructions}</small></div>
          <div><strong>{fields.Memory}</strong>
            {old && <small>Previous · {old.apps[name]?.Memory ?? 'Unknown'} · {old.apps[name]?.Instructions ?? 'Unknown'}</small>}
          </div>
        </div>)}
      </div>
      <p className="hint">Credentials are omitted from every comparison. A missing setting means SOPs couldn’t verify it.</p>
      {setup.policy && <button className="link" onClick={()=>action.act(()=>source(policy))}>Open the coding memory policy</button>}
      <details><summary>Keyboard shortcuts</summary>
        <div className="stack">
          <p>Use {info.system === 'macos' ? 'Command' : 'Ctrl'} with the keys below.</p>
          <p><kbd>+</kbd> Zoom in · <kbd>−</kbd> Zoom out · <kbd>0</kbd> Reset zoom</p>
          <p><kbd>F</kbd> Find · <kbd>K</kbd> Search SOPs · <kbd>S</kbd> Save</p>
          <p><kbd>J</kbd> Quick note · <kbd>1</kbd> Instructions · <kbd>2</kbd> Skills · <kbd>3</kbd> Prompts</p>
          <p>In Prompts, use <kbd>N</kbd> to start a new prompt and <kbd>Enter</kbd> to save an edit.</p>
        </div>
      </details>
      <details><summary>Files and security</summary><div className="stack">
        <div><h3>Setup folder</h3><code>{setup.root}</code></div>
        <div><h3>Private drafts, prompts, history and backups</h3><code>{data.data}</code></div>
        <p>{data.encryption ? 'Encrypted setup detected. ' + (data.hasKeyFile ? 'Local key file present. Enrollment is unverified.' : 'No local age key file was found.') : 'No encrypted setup detected.'}
          {data.encryption && ' Use the existing secure workflow to make sensitive changes.'}</p>
        <p>SOPs encryption tool · {data.hasSops ? 'Available' : 'Not detected'}</p>
        <button className="button" onClick={()=>action.act(async () => {
          const dir = await call('exportTemplate')
          if (dir) notify('Exported applied shared instructions to '+dir)
        })}>Export shared instructions as a new setup…</button>
      </div></details>
      <details><summary>Optional command line</summary><div className="stack">
        <p>{data.hasCli ? 'A command named sopsctl is already available. SOPs will leave it alone.' :
          'The separate sopsctl download uses your existing local drafts and backups. Place it in your personal tools folder to use it from a terminal.'}</p>
        <pre className="file-view">{'sopsctl status\nsopsctl edit --shared\nsopsctl preview --agent codex --here --sources'}</pre>
      </div></details>
      <small>SOPs {data.version} · {info.platform} · Overseed AI</small>
    </>}
  </Dialog>
}
