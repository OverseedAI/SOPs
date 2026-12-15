import { useMemo, useState } from 'react'
import { diffLines } from 'diff'
import { call, shared, toggle, type Action, type Change, type Options } from './api'
import { Alert, Dialog, Select, useAction, useLoad } from './components/Controls'
import { Diff, FileChange } from './components/Diff'
import { useDesk } from './desk'
import { RuleChecks, sourceTitle } from './Instructions'

const titles: Record<Action,string> = {
  apply: 'Review changes',
  publish: 'Review and publish',
  update: 'Update from remote',
  restore: 'Review a restore',
}

const verbs: Record<Action,string> = {
  apply: 'Apply locally',
  publish: 'Publish change',
  update: 'Apply update',
  restore: 'Restore these files',
}

export function ReviewPanel({action, receipt}: {action: Action, receipt?:string}) {
  const {setup, show, draft, reload, notify, info, flow} = useDesk()
  const enabled = setup.agents.filter(a => a.enabled)
  const [targets,setTargets] = useState<string[]>(action === 'restore' ? [] : enabled.map(a=>a.id))
  const [overwrite,setOverwrite] = useState<string[]>([])
  const [mode, setMode] = useState(action)
  const options:Options = {action:mode,receipt,targets,overwrite}
  const {data:plan,busy,error,refresh} = useLoad(() => call('review',{options}),[mode,receipt,targets,overwrite])
  const operation = useAction()
  const [checked,setChecked] = useState(false)
  const close = () => { if (!operation.busy) show() }
  const confirm = () => operation.act(async () => {
    if (!plan || busy || error) return
    const result = await call('apply',{options:plan.options,token:plan.token})
    await reload()
    await draft.refresh()
    show()
    notify(result.result)
  })
  const blocked = !!plan?.blocked.length || plan?.changes.some(c=>c.needsApproval)
  const hasChanges = !!plan && (plan.changes.length > 0 || plan.publication.length > 0 || plan.links.length > 0 || plan.retained.length > 0)
  const sharing = info.computers.filter(c=>c.sending)
  const showApps = mode !== 'restore'
  const choice = () => {setMode(mode === 'apply' ? 'publish' : 'apply');setChecked(false)}
  return <Dialog title={titles[mode]} close={close} wide error={operation.error || error}
    intro={mode === 'apply' ? 'Review your source edits and the files they’ll produce. SOPs keeps a local backup.' :
      mode === 'publish' ? 'Apply here, commit the reviewed sources and push to your private repository.' :
      mode === 'update' ? 'Preview the remote changes before updating this folder and your selected apps.' :
      'SOPs keeps a new backup before restoring. Your shared Git history stays intact.'}
    actions={<>
      {setup.git && (mode === 'publish' || mode === 'apply') && <button className="link" onClick={choice} disabled={operation.busy}>{mode === 'publish' ? 'Apply here only' : 'Publish to Git…'}</button>}
      <span className="grow"/>
      <button className="button" onClick={close} disabled={operation.busy}>{!hasChanges && !busy ? 'Done' : 'Cancel'}</button>
      {error || operation.error ? <button className="button" onClick={() => {operation.setError('');refresh()}}>Refresh review</button> : null}
      {(hasChanges || busy) && <button className="button primary" onClick={confirm}
        disabled={busy || operation.busy || !!error || !hasChanges || !!blocked || !!operation.error || (mode === 'publish' && !checked)}>
        {operation.busy ? 'Checking and applying…' : verbs[mode]}</button>}
    </>}>
    {showApps && <div>
      <div className="row between wrap"><h3>Apps on this {info.platform}</h3>
        <button className="link" onClick={() => show({type:'agents'})}>Choose apps</button></div>
      <div className="row wrap app-options">
        {enabled.map(a=><label key={a.id} className="check">
          <input type="checkbox" checked={targets.includes(a.id)} onChange={() => {setTargets(toggle(targets,a.id));setChecked(false)}}/>{a.name}</label>)}
        {targets.length === 0 && <p className="muted">Only setup files will change. You can connect an app later.</p>}
      </div>
    </div>}
    {busy ? <p role="status">Checking files…</p> : plan && !error && <>
      {Object.entries(plan.hints).map(([app,hints])=>
        <RuleChecks key={app} hints={hints} label={setup.agents.find(a=>a.id===app)?.name ?? app} incoming={mode === 'update'}/>)}
      {plan.retained.map(folder=><div className="note-box" key={folder}>
        <strong>Keep this local skill</strong>
        <p>Files have changed outside SOPs. Unlinking will leave this entire folder as it is and stop managing it.</p>
        <code>{folder}</code>
      </div>)}
      {plan.links.length > 0 && <div className="stack note-box">
        <h3>Skill availability</h3>
        {plan.links.map(link => <p key={link.skill}><strong>{link.skill}</strong> · {link.before.join(', ') || 'No apps'} → {link.after.join(', ') || 'No apps'}</p>)}
        {showApps && <small>Unchecked apps keep their current files.</small>}
      </div>}
      {plan.branch && <p className="note-box">Branch <code>{plan.branch.branch}</code> · {plan.branch.head.slice(0,9)} · Remote {plan.branch.upstream.slice(0,9)}</p>}
      {plan.blocked.map((note,i)=><Alert key={i}>{note}</Alert>)}
      {!!plan.blocked.length && <button className="link" onClick={() => show({type:'manageDrafts'})}>Open private edits</button>}
      {!hasChanges && !blocked && <div className="note-box">
        {mode === 'update' ? 'The local folder already matches the remote.' : 'Everything selected is up to date.'}
      </div>}
      {!!plan.changes.length && <div className="divided">
        {plan.changes.map((change,index) => <div className="stack" key={change.path}>
          <h3>{change.kind === 'source' ? sourceTitle(change.id,setup,info.platform) :
            change.kind === 'output' ? 'Generated instructions for ' + (setup.agents.find(a=>a.id===change.id)?.name ?? change.id) : 'Linked skill file'}</h3>
          <FileChange change={change} expanded={index === 0 || change.needsApproval}/>
          {mode !== 'restore' && change.kind==='output' && (change.needsApproval || overwrite.includes(change.id)) &&
            <Repair change={change} approve={() => setOverwrite(toggle(overwrite,change.id))} approved={overwrite.includes(change.id)}/>}
        </div>)}
      </div>}
      {mode === 'publish' && <>
        <h3>What will be pushed</h3>
        {plan.publication.map(c=><FileChange key={c.id} change={c}/>)}
        <label className="check"><input type="checkbox" checked={checked} onChange={e=>setChecked(e.target.checked)}/>I reviewed every change above for the private repository.</label>
      </>}
      {mode === 'apply' && sharing.length > 0 && <p className="note-box">
        Nothing goes to another computer until you <button className="link" onClick={() => show({type:'computers'})}>publish from Computers</button>.
      </p>}
      {mode === 'apply' && !hasChanges && !sharing.length && !!setup.lastRevision &&
        <button className="link" onClick={() => flow({type:'invite'})}>Add another computer</button>}
    </>}
  </Dialog>
}

function Repair({change,approved,approve}:{change:Change,approved:boolean,approve:()=>void}) {
  const {setup,draft,info,reload,show,notify} = useDesk()
  const [destination,setDestination] = useState('hosts/'+setup.host+'/'+change.id+'.md')
  const [selected,setSelected] = useState<number[]>([])
  const {busy,error,act} = useAction()
  const choices = ['hosts/'+setup.host+'/'+change.id+'.md','agents/'+change.id+'/extra.md','hosts/'+setup.host+'/host.md',shared]
  const lines = useMemo(() => {
    const clean = (text:string) => text.replace(/^<!-- (?:GENERATED by 'agents apply'|Generated by SOPs).*?-->\r?\n(?:\r?\n)?/,'')
    return (diffLines(clean(change.previous ?? ''), clean(change.before ?? ''),{maxEditLength:3500}) ?? [])
      .filter(chunk=>chunk.added).flatMap(c=>c.value.split(/\r?\n/)).filter(line=>line.trim() !== '')
  },[change])
  const copy = () => act(async () => {
    const doc = await call('document',{id:destination})
    const ending = doc.text.includes('\r\n') ? '\r\n' : '\n'
    const passages = lines.filter((_,index) => selected.includes(index))
    const additions = passages.filter(line=>!doc.text.split(/\r?\n/).includes(line))
    if (!additions.length) throw new Error('These lines are already in this source.')
    const next = doc.text + (doc.text && !doc.text.endsWith('\n') ? ending : '') + additions.join(ending) + ending
    await call('save',{edits:[{id:doc.id,version:doc.version,text:next}]})
    await reload()
    await draft.refresh()
    show()
    notify('Added the selected lines to a private draft. Review it before applying.')
  })
  return <div className="stack note-box">
    <div><h3>{change.previous ? 'Edited outside SOPs' : 'This file already has instructions'}</h3>
      <p className="muted">{change.previous ? 'Compare the existing file and the last copy SOPs wrote.' : 'There’s no previous render to compare. Check the current file above.'}</p></div>
    {change.previous && <details><summary>Compare with the last generated copy</summary><Diff before={change.previous} after={change.before}/></details>}
    {!!lines.length && <details><summary>Keep individual lines in a draft</summary>
      <div className="stack">
        <div className="file-view">{lines.map((line,index)=><label key={index} className="check">
          <input type="checkbox" checked={selected.includes(index)} onChange={() => setSelected(s=>s.includes(index)?s.filter(i=>i!==index):[...s,index])}/>
          <span>{line}</span></label>)}</div>
        <div className="row wrap between">
          <Select label="Save selected lines to" value={destination} onChange={setDestination}>{choices.map(id=>
            <option key={id} value={id}>{sourceTitle(id,setup,info.platform)}</option>)}</Select>
          <button className="button" disabled={!selected.length || busy} onClick={copy}>Add to draft</button>
        </div>
        <code>{destination}</code>
        {error && <Alert>{error}</Alert>}
      </div>
    </details>}
    <label className="check"><input type="checkbox" checked={approved} onChange={approve}/>
      Back up this file in History and replace it with the generated version</label>
  </div>
}
