import { useState } from 'react'
import { call, shared, skillFile, skillOf, toggle, type CloudStatus, type Edition } from './api'
import { Alert, Dialog, useAction, useLoad } from './components/Controls'
import { Diff } from './components/Diff'
import { useDesk } from './desk'
import { sourceTitle } from './Instructions'

type Props = {
  status: CloudStatus
  back: () => void
  done: (version: number) => Promise<void>
}

export function PublishFiles({status, back, done}: Props) {
  const {setup, info, changes} = useDesk()
  const [selection, setSelection] = useState<string[]>()
  const [reviewing, setReviewing] = useState(false)
  const [search, setSearch] = useState('')
  const {data, busy, error, refresh} = useLoad(async () => {
    const paths = await call('cloudChoices')
    const previous = status.head ? await call('cloudVersion', {version: status.head}) : null
    const current = Object.keys(previous?.files ?? {}).filter(id => id !== shared)
    return {paths, current, available: [...new Set([...current,...paths])]}
  }, [status.head])
  const selected = selection ?? data?.current ?? []
  const missing = selected.filter(path => !data?.paths.includes(path))
  const visible = data?.available.filter(id => (sourceTitle(id,setup,info.platform)+' '+id).toLowerCase().includes(search.toLowerCase())) ?? []
  const choose = (id:string) => {
    const skill = skillOf(id)
    if (!skill) return setSelection(toggle(selected,id))
    const entry = skillFile(skill)
    if (entry===id && selected.includes(id)) return setSelection(selected.filter(path => skillOf(path)!==skill))
    const next = toggle(selected,id)
    if (next.includes(id) && !next.includes(entry)) next.push(entry)
    setSelection(next)
  }
  if (reviewing) return <PublishReview status={status} selected={selected} back={()=>setReviewing(false)} done={done}/>
  return <Dialog title="Choose what to publish" close={back}
    intro="Use the files already saved to this setup. Computer-specific instructions and private edits stay here."
    error={error} actions={<>
      <button className="button" onClick={back}>Back</button>
      {error ? <button className="button" onClick={refresh}>Try again</button> :
        <button className="button primary" disabled={!data || busy || !!missing.length} onClick={()=>setReviewing(true)}>Review version</button>}
    </>}>
    {changes>0 && <p className="note-box">You have private edits. Apply them locally first if you want them in this version.</p>}
    <div className="mini-stack"><strong>Shared instructions</strong><small>Always included · {shared}</small></div>
    {busy && <p role="status">Checking available files…</p>}
    {!!data?.available.length && <div className="stack">
      <div><h3>App additions and skill notes</h3>
        <p className="muted">Uncheck a file to leave it out of the new version. Copies already on other computers stay there.</p></div>
      {data.available.length>6 && <input type="search" aria-label="Search additions and skills" placeholder="Search additions and skills" value={search} onChange={e=>setSearch(e.target.value)}/>}
      {!!missing.length && <Alert>Some previously shared files are unavailable here. Review the latest version or uncheck the missing files.</Alert>}
      <div className="boxed cloud-files">
        {visible.map(id=><label className="item check" key={id}>
          <input type="checkbox" checked={selected.includes(id)} onChange={()=>choose(id)} disabled={!data.paths.includes(id) && !selected.includes(id)}/>
          <span className="grow"><strong>{sourceTitle(id,setup,info.platform)}</strong>
            <small>{!data.paths.includes(id) && 'Unavailable here · '}{id}</small></span>
        </label>)}
        {!visible.length && <p className="item">No files match.</p>}
      </div>
    </div>}
    <small>Everyone invited can read this version and earlier versions. Check for sensitive details before publishing.</small>
  </Dialog>
}

type ReviewProps = Props & { selected: string[], restore?: number }

export function PublishReview({status, selected, restore, back, done}: ReviewProps) {
  const {setup} = useDesk()
  const {data, busy, error, refresh} = useLoad(() => call('cloudPublish', {selected,restore}), [restore,selected])
  const operation = useAction()
  const [accepted,accept] = useState<string>()
  const newer = !restore && status.head > (status.applied ?? 0)
  const needsApproval = newer && data?.token !== accepted
  const before = data?.before?.files ?? {}
  const after = data?.after.files ?? {}
  const paths = [...new Set([...Object.keys(after), ...Object.keys(before)])]
  const changed = paths.filter(path => before[path] !== after[path])
  const removed = changed.filter(path => !(path in after))
  const stale = data && status.head!==data.parent
  const submit = () => operation.act(async () => {
    if (!data || stale || needsApproval) return
    const result = await call('cloudPublish',{selected,restore,token:data.token})
    if (result.published) await done(result.published)
  })
  const close = () => { if (!operation.busy) back() }
  return <Dialog title={restore ? 'Restore version '+restore+'?' : 'Review version '+(status.head+1)}
    intro={restore ? 'This adds a new version to private sync. Existing history stays available. Review the new version separately to apply it here.' :
      'Computers with automatic sync may apply this version. Your local app files stay as they are.'}
    close={close} wide error={operation.error || error} actions={<>
      <button className="button" disabled={operation.busy} onClick={close}>Back</button>
      {(error || operation.error) && <button className="button" onClick={()=>{operation.setError('');refresh()}}>Refresh review</button>}
      {!stale && !!changed.length && <button className="button primary" disabled={!data || busy || !!error || operation.busy || !!operation.error || needsApproval}
        onClick={submit}>{operation.busy ? 'Publishing…' : 'Publish version '+(status.head+1)}</button>}
    </>}>
    {busy && <p role="status">Comparing the files…</p>}
    {stale && <Alert>A new version arrived. Return to Private sync and refresh before publishing.</Alert>}
    {data && !busy && !stale && !error && <>
      {!changed.length ? <p className="note-box">These files already match version {data.parent}. There’s nothing new to publish.</p> : <>
        <p>Sharing with <strong>{data.recipients.map(d => d.name).join(', ')}</strong> and future invitees.</p>
        {data.automatic && !restore && <p className="note-box">Future saves to these files sync automatically.
          {data.targets.length ? ' Updates will also go to '+data.targets.map(id=>setup.agents.find(a=>a.id===id)?.name ?? id).join(', ')+' here.' :
            ' Incoming changes update setup files only.'} You can turn this off in Private sync.</p>}
        {newer && <label className="check note-box">
          <input type="checkbox" checked={accepted === data.token} disabled={operation.busy}
            onChange={event => accept(event.target.checked ? data.token : undefined)}/>
          <span>I reviewed version {status.head} and want to publish these changes.
            <small>This computer hasn’t applied that version. Publishing can undo changes from another computer. Earlier versions stay available.</small>
          </span>
        </label>}
        {!!removed.length && <Alert>{removed.length===1 ? 'One file will be left out' : removed.length+' files will be left out'} of this version. Existing local copies stay in place.</Alert>}
        {changed.map((path,index)=><details key={path} open={index===0 || !(path in after)}>
          <summary>{!(path in after) ? 'Stop sharing' : !(path in before) ? 'Add' : 'Update'} <code>{path}</code></summary>
          <Diff before={before[path] ?? null} after={after[path] ?? null}/>
        </details>)}
      </>}
      <ReadFiles edition={data.after}/>
    </>}
  </Dialog>
}

export function ReadFiles({edition}: {edition: Edition}) {
  const entries = Object.entries(edition.files)
  return <div className="stack">
    <h3>{entries.length === 1 ? '1 file in this version' : entries.length+' files in this version'}</h3>
    {entries.map(([id,text])=><details key={id}><summary><code>{id}</code></summary>
      <pre className="file-view" tabIndex={0}>{text || 'Empty document'}</pre>
    </details>)}
  </div>
}
