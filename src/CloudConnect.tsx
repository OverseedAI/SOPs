import { useState } from 'react'
import { FileKey2, LockKeyhole } from 'lucide-react'
import { call, type InvitationReview } from './api'
import { Dialog, useAction } from './components/Controls'

type Props = {
  initialName: string
  start: boolean
  pending: boolean
  close: () => void
  ready: () => Promise<void>
}

export function CloudConnect({initialName, start, pending, close, ready}: Props) {
  const [name, setName] = useState(initialName)
  const [review, setReview] = useState<InvitationReview>()
  const [code, setCode] = useState('')
  const [paste, setPaste] = useState(false)
  const [started, setStarted] = useState(!start)
  const [interrupted, setInterrupted] = useState(pending)
  const [forgetting, setForgetting] = useState(false)
  const [automatic, setAutomatic] = useState(true)
  const {act, busy, error, setError} = useAction()
  const inspect = () => act(async () => {
    const invitation = await call('cloudInspect', paste ? {code: code.trim()} : {})
    if (invitation) setReview(invitation)
  })
  const reset = () => {
    setCode('')
    setReview(undefined)
    setError('')
    setPaste(false)
    setForgetting(false)
  }
  const join = () => act(async () => {
    if (!review) return
    if (!started) {
      await call('start', {name: name.trim()})
      setStarted(true)
    }
    try {
      const connection = await call('cloudJoin', {proof: review.proof, path: review.path, name: name.trim(),
        code: review.path ? undefined : code.trim()})
      if (!automatic) await call('cloudAutomatic', {device: connection.device, enabled:false})
    } catch (cause) {
      setInterrupted(!!(await call('summary')).setup?.cloud?.pending)
      throw cause
    }
    setCode('')
    await ready()
  })
  const forget = () => act(async () => {
    await call('cloudLeave', {forget: true})
    setInterrupted(false)
    reset()
    close()
  })
  return <Dialog title={forgetting ? 'Forget this connection?' : review ? 'Connect this computer?' : 'Private sync'}
    close={() => {if (!busy) close()}} error={error}
    actions={<>
      <button className="button" disabled={busy} onClick={review || forgetting ? reset : close}>{review || forgetting ? 'Back' : 'Cancel'}</button>
      {forgetting ? <button className="button danger" onClick={forget} disabled={busy}>Forget connection</button> :
        review ? <button className="button primary" disabled={busy || !name.trim()} onClick={join}>
          {busy ? 'Connecting…' : 'Connect this computer'}</button> :
        <button className="button primary" disabled={busy || (paste && !code.trim())} onClick={inspect}>
          {paste ? 'Check invitation' : <><FileKey2 size={17}/>Open invitation…</>}
        </button>}
    </>}>
    {forgetting ? <p>This deletes the saved keys on this computer. If the server already accepted the invitation, an owner will need to remove this computer. Keep the original invitation to retry first.</p> :
      review ? <>
        <div className="note-box mini-stack"><strong>Connect only if you trust this server</strong><code>{review.origin}</code></div>
        <label className="field">Computer name
          <input data-focus autoFocus value={name} onChange={e => setName(e.target.value)} maxLength={64} disabled={busy}/>
          <small>Other computers in this workspace will see this name.</small>
        </label>
        <label className="check">
          <input type="checkbox" checked={automatic} disabled={busy} onChange={e=>setAutomatic(e.target.checked)}/>
          <span><strong>Automatic sync</strong>
            <small>After your first review, SOPs shares saved changes and applies updates to the apps you choose. Conflicts wait for you.</small></span>
        </label>
        <p>Joining leaves your files untouched. Private drafts stay on this computer.</p>
      </> : <>
        <p>Share instructions between computers, even when the other computer is offline.</p>
        <div className="row top"><LockKeyhole size={20} className="green"/><div className="grow">
          <strong>Only invited computers have the key</strong>
          <p className="muted">Instructions, skill notes and computer names are encrypted here before sharing. Private drafts stay here.</p>
        </div></div>
        {interrupted && <div className="note-box mini-stack">
          <strong>Finish connecting</strong>
          <p>Retry with the same invitation and computer name.</p>
          <button className="link" disabled={busy} onClick={() => setForgetting(true)}>Forget the interrupted connection…</button>
        </div>}
        {paste ? <label className="field">Invitation code
          <input type="password" autoComplete="off" spellCheck={false} value={code} placeholder="Paste the entire code"
            disabled={busy} onChange={e => setCode(e.target.value)} onKeyDown={e => {if (e.key === 'Enter' && code.trim()) inspect()}}/>
        </label> : <p className="muted">Use your owner file or ask the owner to choose <strong>Private sync → Invite a computer</strong>.</p>}
        <button className="link" disabled={busy} onClick={() => {setError(''); setCode(''); setPaste(!paste)}}>
          {paste ? 'Use a file instead' : 'I have a code to paste'}
        </button>
      </>}
  </Dialog>
}
