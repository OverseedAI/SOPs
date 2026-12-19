import { useState } from 'react'
import { call, date, type Placement, type RequestReview, type SkillChange, type SkillComputer, type SkillDecision, type SkillRequest } from './api'
import { Alert, useAction } from './components/Controls'
import { useDesk } from './desk'

function useRequest() {
  const {sync, draft, reload, notify} = useDesk()
  const operation = useAction()
  const {device,refresh} = sync.skills
  function respond(request:SkillRequest, decision:SkillDecision) {
    if (!device) return
    operation.act(async () => {
      if (decision==='draft') await draft.save()
      await call('resolveSkillRequest', {device,id:request.id,proof:request.proof,decision})
      if (decision==='draft') {
        await reload()
        notify('Added to your private draft. Choose Review skill copies to apply it.')
      }
      await refresh()
    })
  }
  return {...operation,respond}
}

export function IncomingRequest({request}: {request:SkillRequest}) {
  const {sync,setup} = useDesk()
  const {data} = sync.skills
  const {busy,error,respond} = useRequest()
  const sender = data?.computers.find(c=>c.device===request.sender)
  const agent = setup.agents.find(a=>a.id===request.app)
  const destination = agent?.name ?? request.app
  return <section className="skill-incoming mini-stack">
    <strong>{sender?.name ?? 'Another computer'} requests a change</strong>
    <p>{request.add ? 'Add a copy for ' + destination : 'Remove the SOPs copy for ' + destination} here?
      {' '}You’ll review the files before applying.</p>
    <small>Version {request.version} · {date(request.created)}</small>
    <div className="row wrap">
      <button className="button primary compact" disabled={busy || !agent || !data?.ready || !!setup.readOnly}
        onClick={()=>respond(request,'draft')}>Add to draft</button>
      <button className="link" disabled={busy} onClick={()=>respond(request,'decline')}>Decline</button>
    </div>
    {error && <Alert>{error}</Alert>}
  </section>
}

function SentRequest({request}: {request:SkillRequest}) {
  const {busy,error,respond} = useRequest()
  const pending = request.decision==='pending'
  return <div className="mini-stack">
    <p>{request.decision==='declined' ? 'Request declined.' : pending ?
      (request.add ? 'Installation' : 'Removal') + ' requested. Waiting for review.' :
      'Request reviewed. The check mark follows the last verified copy.'}</p>
    <button className="link" disabled={busy} onClick={()=>respond(request,'cancel')}>
      {pending ? 'Cancel request' : 'Dismiss request'}
    </button>
    {error && <Alert>{error}</Alert>}
  </div>
}

type Proposal = {change:SkillChange,review:RequestReview}

export function RemoteCopy({skill,computer,app,name,state,stale}:{
  skill:string, computer:SkillComputer, app:string, name:string, state:Placement, stale:boolean
}) {
  const {sync,notify} = useDesk()
  const {data,device,refresh} = sync.skills
  const {act,busy,error,setError} = useAction()
  const [proposal,setProposal] = useState<Proposal>()
  const sent = data?.requests.find(r=>r.sender===device && r.target===computer.device && r.skill===skill && r.app===app &&
    (r.decision!=='reviewed' || (r.add ? state==='absent' : state==='managed')))
  const add = state==='absent'
  const eligible = add || state==='managed'
  const available = !stale && data?.ready && eligible
  const review = () => act(async () => {
    if (!device || !available) return
    const change = {target:computer.device,version:data.head,skill,app,add}
    const result = await call('requestSkill',{device,change})
    setProposal({change,review:result})
  })
  const send = () => act(async () => {
    if (!proposal || !device || !available) return
    await call('requestSkill',{device,change:proposal.change,token:proposal.review.token})
    setProposal(undefined)
    notify('Request sent to '+computer.name+' for review.')
    await refresh()
  })
  const detail = {
    linked:'This app reads the shared folder directly. SOPs leaves its link in place.',
    managed:'SOPs manages a copy for this app.',
    readOnly:'A copy was verified here. Manage it on that computer.',
    absent:'This app has no copy of the shared skill.',
    conflict:'Check the existing files on that computer before changing this skill.',
  }
  return <div className="mini-stack">
    <h3>{name} on {computer.name}</h3>
    {proposal && available && proposal.change.add===add && proposal.change.version===data.head ?
      <>
        <p>{add?'Add a copy for ':'Remove the managed copy for '}{proposal.review.appName} on {proposal.review.targetName}?</p>
        <small>Version {proposal.change.version} · Only a request is sent. That computer must review it before files change.</small>
        <div className="row wrap">
          <button className="button primary compact" disabled={busy} onClick={send}>Send request</button>
          <button className="link" disabled={busy} onClick={()=>{setProposal(undefined);setError('')}}>Cancel</button>
        </div>
      </> :
      <>
        <p>{stale ? 'This is the last report. Check for a newer one before requesting changes.' : detail[state]}</p>
        {sent ? <SentRequest request={sent}/> : available &&
          <button className="button compact" disabled={busy} onClick={review}>
            {add?'Request a copy…':'Request removal…'}
          </button>}
      </>}
    {error && <Alert>{error}</Alert>}
  </div>
}
