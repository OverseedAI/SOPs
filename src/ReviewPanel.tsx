import { useEffect, useMemo, useRef, useState } from 'react'
import { diffLines } from 'diff'
import { call, shared, toggle, type Action, type Change, type Options } from './api'
import { Alert, Dialog, Select, useAction, useLoad } from './components/Controls'
import { Diff, FileChange } from './components/Diff'
import { SkillReview } from './components/SkillReview'
import { groupReviewFiles, libraryOnly } from './reviewFiles'
import { ReviewLink, SharedSkillLinks, useReplacements } from './components/ReviewChoices'
import { useDesk } from './desk'
import { RuleChecks, sourceTitle } from './Instructions'

const titles: Record<Action,string> = {
  apply: 'Review changes',
  restore: 'Review a restore',
}

const verbs: Record<Action,string> = {
  apply: 'Apply locally',
  restore: 'Restore these files',
}

export function ReviewPanel({action, receipt, copiesFor: requested}: {action: Action, receipt?:string, copiesFor?:string}) {
  const {setup, show, draft, reload, notify, info, flow, page, sync} = useDesk()
  const enabled = setup.agents.filter(a => a.enabled)
  const [copiesFor] = useState(() => requested ?? (page==='skills' && action==='apply' &&
    setup.linkDrafts.length===1 && !setup.drafts.length && !draft.doc?.dirty ? setup.linkDrafts[0] : undefined))
  const [targets,setTargets] = useState<string[]>(action === 'restore' || copiesFor ? [] : enabled.map(a=>a.id))
  const replacements = useReplacements()
  const nextDecision = useRef<HTMLDivElement>(null)
  const options:Options = {action,receipt,copiesFor,targets,overwrite:replacements.overwrite}
  const {data:plan,busy,error,refresh} = useLoad(async () => {
    const next = await call('review',{options})
    replacements.verify(next.changes)
    return next
  },[action,receipt,copiesFor,targets,replacements.overwrite])
  const operation = useAction()
  const locked = busy || operation.busy
  const repairs = plan?.changes.filter(change => change.kind === 'output' &&
    (change.needsApproval || plan.options.overwrite.includes(change.id))) ?? []
  const pending = plan?.changes.filter(change => change.needsApproval) ?? []
  const issues = plan?.blocked.length ?? 0
  const blocked = issues > 0 || pending.length > 0
  const files = plan?.changes.filter(change => !repairs.includes(change)) ?? []
  const { bundles, other } = groupReviewFiles(files, setup.agents)
  const saveLibrary = plan && libraryOnly(plan)
  const changeTarget = (id:string) => {
    replacements.forget(id)
    setTargets(toggle(targets,id))
  }
  const retry = () => {
    operation.setError('')
    replacements.reset()
    refresh()
  }
  const close = () => { if (!operation.busy) show() }
  const confirm = () => operation.act(async () => {
    if (!plan || locked || blocked || error || operation.error) return
    const result = await call('apply',{options:plan.options,token:plan.token})
    await reload()
    await draft.refresh()
    show()
    notify(copiesFor ? 'Updated skill availability on this '+info.platform+'.' :
      plan.autoShare.length ? 'Saved here. Changes are queued for private sync.' :
      saveLibrary ? 'Saved to your skill library.' :
      action === 'apply' && !targets.length ? 'Saved the setup files locally.' : result.result)
    if (copiesFor && setup.cloud?.skillReporting && setup.sync?.enabled) void sync.skills.refresh(true)
  })
  const canPublish = setup.cloud && !setup.cloud.pending && action === 'apply' && !copiesFor
  const hasChanges = !!plan && (plan.changes.length > 0 || plan.links.length > 0 || plan.retained.length > 0)
  const sharing = info.computers.filter(c=>c.sending)
  const showApps = action !== 'restore' && !copiesFor
  const agentName = (id:string) => setup.agents.find(a=>a.id===id)?.name ?? id
  return <Dialog title={copiesFor ? 'Review skill copies' : titles[action]} close={close} wide error={operation.error || error}
    intro={copiesFor ? 'Only the listed copies on this '+info.platform+' will change. Your shared skill, instructions and other drafts stay as they are.' :
      action === 'apply' ? 'Review your edits and choose which apps to update. SOPs backs up files before replacing them.' :
      'SOPs keeps a new backup before restoring.'}
    actions={<>
      {canPublish && !hasChanges && !blocked && !busy && !error &&
        <button className="link" onClick={()=>show({type:'cloud',publish:true})}>Review for private sync</button>}
      {!error && !operation.error && <ReviewLink count={issues || pending.length} issue={issues > 0} target={nextDecision}/>}
      <span className="grow"/>
      <button className="button" onClick={close} disabled={operation.busy}>{!hasChanges && !busy ? 'Done' : 'Cancel'}</button>
      {error || operation.error ? <button className="button primary" disabled={locked} onClick={retry}>Refresh review</button> :
        (hasChanges || busy) && <button className="button primary" onClick={confirm} disabled={locked || !hasChanges || blocked}>
          {operation.busy ? 'Saving…' : plan?.autoShare.length ? targets.length ? 'Apply and sync' : 'Save and sync' :
            showApps && !targets.length ? 'Save setup files' : saveLibrary ? 'Save to library' : verbs[action]}</button>}
    </>}>
    {!!plan?.autoShare.length && !error && <div className="note-box mini-stack">
      <strong>These edits will be shared with your workspace</strong>
      {plan.autoShare.length === 1 ? <code>{plan.autoShare[0]}</code> :
        <details><summary>Files to sync ({plan.autoShare.length})</summary>
          {plan.autoShare.map(path=><div key={path}><code>{path}</code></div>)}</details>}
      <small>To keep this save local, turn off automatic sync in <button className="link" disabled={locked}
        onClick={()=>show({type:'cloud'})}>Private sync</button> before saving.</small>
    </div>}
    {showApps && <div>
      <div className="row between wrap"><h3>Apps on this {info.platform}</h3>
        <div className="row wrap">
          {targets.length > 1 && <button className="link" disabled={locked} onClick={() => {
            replacements.reset()
            setTargets([])
          }}>Skip all apps</button>}
          <button className="link" disabled={locked} onClick={() => show({type:'agents'})}>Manage apps</button>
        </div></div>
      <div className="row wrap app-options">
        {enabled.map(a=><label key={a.id} className="check">
          <input type="checkbox" disabled={locked} checked={targets.includes(a.id)} onChange={() => changeTarget(a.id)}/>{a.name}</label>)}
        {targets.length === 0 && <p className="muted" role="status">Only setup files will be saved.</p>}
      </div>
    </div>}
    {busy && <p role="status" className={plan ? 'sr' : undefined}>Checking files…</p>}
    {plan && !error && <>
      <SharedSkillLinks plan={plan} agents={setup.agents}/>
      {issues > 0 && <div className="stack review-target" tabIndex={-1} ref={nextDecision} role="group" aria-label="Issues to resolve">
        {plan.blocked.map((note,i)=><Alert key={i}>{note}</Alert>)}
        <div className="row wrap">
          {setup.drafts.length > 0 && <button className="link" disabled={locked} onClick={() => show({type:'manageDrafts'})}>Open private edits</button>}
          <button className="link" disabled={locked} onClick={retry}>Check again</button>
        </div>
      </div>}
      {repairs.map(change => {
        const name = setup.agents.find(a=>a.id===change.id)?.name ?? change.id
        const approved = replacements.overwrite.includes(change.id)
        return <div key={change.path} className={'stack review-target replacement' + (approved ? ' approved' : '')}
          role="group" aria-label={name + ' instructions'} tabIndex={-1}
          ref={!issues && pending[0] === change ? nextDecision : null}>
          <Repair change={change} name={name} approved={approved} locked={locked}
            skip={() => changeTarget(change.id)} approve={() => replacements.toggle(change)}/>
        </div>
      })}
      {Object.entries(plan.hints).map(([app,hints])=>
        <RuleChecks key={app} hints={hints} label={setup.agents.find(a=>a.id===app)?.name ?? app}/>)}
      {plan.retained.map(folder=><div className="note-box" key={folder}>
        <strong>Keep this local skill</strong>
        <p>Files have changed outside SOPs. Unlinking will leave this entire folder as it is and stop managing it.</p>
        <code>{folder}</code>
      </div>)}
      {plan.links.length > 0 && <div className="stack note-box">
        <h3>Copies managed by SOPs</h3>
        {plan.links.map(link => <p key={link.skill}><strong>{link.skill}</strong> · {link.before.map(agentName).join(', ') || 'No apps'} → {link.after.map(agentName).join(', ') || 'No apps'}</p>)}
        {showApps && <small>Unchecked apps keep their current files.</small>}
      </div>}
      {!hasChanges && !blocked && <div className="note-box">
        {enabled.length && !targets.length ? 'No setup edits to save. Select an app above to review its files.' : 'Everything selected is up to date.'}
      </div>}
      {bundles.map(bundle => <SkillReview key={bundle.skill} bundle={bundle}
        showLibraryHint={action === 'apply' && !plan.sharedLinks[bundle.skill]?.length &&
          !plan.links.some(link => link.skill === bundle.skill && link.after.length)}/>)}
      {!!other.length && <div className="divided">
        {other.map((change,index) => <div className="stack" key={change.path}>
          <h3>{change.kind === 'source' ? sourceTitle(change.id,setup,info.platform) :
            change.kind === 'output' ? 'Generated instructions for ' + agentName(change.id) : 'Skill file for '+agentName(change.id)}</h3>
          <FileChange change={change} expanded={!bundles.length && index === 0}/>
        </div>)}
      </div>}
      {showApps && sharing.length > 0 && <p className="note-box">
        Nearby computers receive changes when you <button className="link" onClick={() => show({type:'computers'})}>publish from Computers</button>.
      </p>}
      {setup.external && files.some(change => change.kind === 'source') && <p className="note-box">This changes your existing setup folder. Other tools that sync it may share these changes.</p>}
      {canPublish && hasChanges && !plan.autoShare.length && files.some(c=>c.kind==='source') &&
        <small>These changes won’t sync automatically. To share eligible files, save them here first, then choose Manage → Private sync.</small>}
      {action === 'apply' && !setup.cloud && !hasChanges && !sharing.length && !!setup.lastRevision &&
        <button className="link" onClick={() => flow({type:'invite'})}>Add nearby computer</button>}
    </>}
  </Dialog>
}

function Repair({change,name,approved,approve,skip,locked}:{
  change:Change, name:string, approved:boolean, approve:()=>void, skip:()=>void, locked:boolean
}) {
  const {setup,draft,info,reload,show,notify} = useDesk()
  const [destination,setDestination] = useState('hosts/'+setup.host+'/'+change.id+'.md')
  const [selected,setSelected] = useState<number[]>([])
  const [showLines,setShowLines] = useState(false)
  const {busy,error,act} = useAction()
  const choices = ['hosts/'+setup.host+'/'+change.id+'.md','agents/'+change.id+'/extra.md','hosts/'+setup.host+'/host.md',shared]
  const lines = useMemo(() => {
    const clean = (text:string) => text.replace(/^<!-- (?:GENERATED by 'agents apply'|Generated by SOPs).*?-->\r?\n(?:\r?\n)?/,'')
    return (diffLines(clean(change.previous ?? ''), clean(change.before ?? ''),{maxEditLength:3500}) ?? [])
      .filter(chunk=>chunk.added).flatMap(c=>c.value.split(/\r?\n/)).filter(line=>line.trim() !== '')
  },[change.before,change.previous])
  useEffect(() => setSelected([]),[lines])
  const copy = () => act(async () => {
    const doc = await call('document',{id:destination})
    const ending = doc.text.includes('\r\n') ? '\r\n' : '\n'
    const passages = lines.filter((_,index) => selected.includes(index))
    const existing = new Set(doc.text.split(/\r?\n/))
    const additions = passages.filter(line=>!existing.has(line))
    if (!additions.length) throw new Error('These lines are already in this source.')
    const next = doc.text + (doc.text && !doc.text.endsWith('\n') ? ending : '') + additions.join(ending) + ending
    await call('save',{edits:[{id:doc.id,version:doc.version,text:next}]})
    await reload()
    await draft.refresh()
    show()
    notify('Added the selected lines to a private draft. Review it before applying.')
  })
  const generated = change.before?.startsWith("<!-- GENERATED by 'agents apply'")
  return <>
    <div className="row between wrap">
      <h3>{change.previous !== null ? name + ' instructions changed outside SOPs' : name + ' already has instructions'}</h3>
      <button className="button compact" onClick={skip} disabled={locked || busy}>Skip {name} this time</button>
    </div>
    <p>{generated ? <>If you use <strong>agents sync</strong> or <strong>agents apply</strong> to update this file, skip {name} this time.</> :
      <>Skip {name} to keep its current file, or approve a replacement below.</>}</p>
    <label className="check"><input type="checkbox" checked={approved} onChange={approve} disabled={locked || busy}/>
      <span><strong>Back up and replace the {name} instructions</strong>
        <small>SOPs saves the original in History before replacing it.</small></span></label>
    <details><summary>Compare changes <code>{change.path}</code></summary><Diff before={change.before} after={change.after}/></details>
    {change.previous !== null && <details><summary>Compare with the last generated copy</summary><Diff before={change.previous} after={change.before}/></details>}
    {!!lines.length && <details onToggle={event => setShowLines(event.currentTarget.open)}><summary>Keep individual lines in a draft</summary>
      {showLines && <div className="stack">
        <div className="file-view">{lines.map((line,index)=><label key={index} className="check">
          <input type="checkbox" checked={selected.includes(index)} onChange={() => setSelected(s=>s.includes(index)?s.filter(i=>i!==index):[...s,index])}/>
          <span>{line}</span></label>)}</div>
        <div className="row wrap between">
          <Select label="Save selected lines to" value={destination} onChange={setDestination}>{choices.map(id=>
            <option key={id} value={id}>{sourceTitle(id,setup,info.platform)}</option>)}</Select>
          <button className="button" disabled={!selected.length || busy || locked} onClick={copy}>Add to draft</button>
        </div>
        <code>{destination}</code>
        {error && <Alert>{error}</Alert>}
      </div>}
    </details>}
  </>
}
