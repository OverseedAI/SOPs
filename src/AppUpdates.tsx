import { useCallback, useEffect, useRef, useState } from 'react'
import { Channel, invoke } from '@tauri-apps/api/core'
import { CheckCircle2, Download, RotateCw } from 'lucide-react'
import { problem, type Setup } from './api'
import { Dialog, Select } from './components/Controls'
import type { Page } from './desk'
import './updates.css'

type Track = 'stable' | 'preview'
type Location = 'open' | 'copy' | 'replace' | 'inspect'
type AppVersion = {
  version: string
  installation: 'automatic' | 'development' | 'packageManager' | 'applications'
  location?: Location
}
type Release = { version: string, notes: string }
type Position = { root: string, id: string, page: Page, agent: string, host: string, promptId?: string }
type Updates = ReturnType<typeof useAppUpdates>
const returnTo = 'sops.reopen'
const day = 24 * 60 * 60 * 1000

export function takePosition(setup: Setup) {
  try {
    const saved = localStorage.getItem(returnTo)
    if (!saved) return
    const position: Position = JSON.parse(saved)
    if (setup.root !== position.root) return
    localStorage.removeItem(returnTo)
    return typeof position.id === 'string' ? position : undefined
  } catch { return }
}

function preference(key: string) {
  try { return localStorage.getItem('sops.updates.' + key) }
  catch { return null }
}

export function useAppUpdates() {
  const [app, setApp] = useState<AppVersion>()
  const [track, setTrack] = useState<Track>('stable')
  const [automatic, setAutomatic] = useState(() => preference('automatic') !== 'false')
  const [phase, setPhase] = useState<'idle'|'checking'|'downloading'|'current'|'installing'>('idle')
  const [progress, setProgress] = useState<number | null>(null)
  const [ready, setReady] = useState<Release>()
  const [checked, setChecked] = useState<Date>()
  const [open, setOpen] = useState(false)
  const [error, setError] = useState('')
  const pending = useRef(false)
  const lastCheck = useRef(0)

  const load = useCallback(async () => {
    try {
      const version = await invoke<AppVersion>('app_version')
      const channel = preference('track')
      setTrack(channel === 'stable' || channel === 'preview' ? channel :
        version.version.includes('-') ? 'preview' : 'stable')
      setApp(version)
      setError('')
    } catch (e) { setError(problem(e)) }
  }, [])

  useEffect(() => { void load() }, [load])

  const check = useCallback(async () => {
    if (pending.current || app?.installation !== 'automatic') return
    pending.current = true
    lastCheck.current = Date.now()
    setPhase('checking')
    setError('')
    setProgress(null)
    setReady(undefined)
    try {
      const progress = new Channel<number | null>()
      progress.onmessage = value => {
        setPhase(current => current === 'checking' ? 'downloading' : current)
        setProgress(value)
      }
      const next = await invoke<Release | null>('prepare_update', {track, progress})
      setReady(next ?? undefined)
      setChecked(new Date())
      setPhase(next ? 'idle' : 'current')
    } catch (e) {
      setPhase('idle')
      setError(problem(e))
    } finally { pending.current = false }
  }, [app, track])

  useEffect(() => {
    if (!automatic || app?.installation !== 'automatic') return
    let timer: number
    const whenDue = () => {
      window.clearTimeout(timer)
      const now = Date.now()
      if (now < lastCheck.current || now - lastCheck.current >= day) void check()
      timer = window.setTimeout(whenDue, Math.max(1000, day - (now - lastCheck.current)))
    }
    whenDue()
    window.addEventListener('focus', whenDue)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener('focus', whenDue)
    }
  }, [automatic, app, check])

  function configure(key: 'track'|'automatic', value: string) {
    try {
      localStorage.setItem('sops.updates.' + key, value)
    } catch {
      setError('SOPs couldn’t save that setting on this computer.')
      return
    }
    setError('')
    if (key === 'automatic') {
      setAutomatic(value === 'true')
    } else {
      lastCheck.current = 0
      setTrack(value === 'preview' ? 'preview' : 'stable')
      setReady(undefined)
      setChecked(undefined)
      setPhase('idle')
    }
  }

  const show = () => {
    setOpen(true)
    if (!app) void load()
    else if (!ready) void check()
  }

  const install = async (leave: (action: () => Promise<void>) => Promise<void>, position?: Position) => {
    if (pending.current || !app || (!ready && !app.location)) return
    pending.current = true
    setOpen(true)
    setError('')
    setPhase('installing')
    try {
      await leave(async () => {
        if (position && app.location !== 'inspect') localStorage.setItem(returnTo, JSON.stringify(position))
        if (app.location) await invoke('install_in_applications', {action:app.location})
        else if (ready) {
          try { await invoke('install_update', {track, version:ready.version}) }
          catch (e) {
            setReady(undefined)
            throw e
          }
        }
      })
    } catch (e) {
      pending.current = false
      setPhase('idle')
      setError(problem(e))
      try { localStorage.removeItem(returnTo) } catch {}
    }
  }

  return {app, ready, open, show, check, configure, phase, progress, error, checked, track, automatic, install,
    close: () => { if (phase !== 'installing') setOpen(false) }}
}

export function UpdateButton({updates, welcome}: {updates: Updates, welcome?: boolean}) {
  const {app, ready} = updates
  if (!app) return null
  const location = app.location
  const title = ready ? 'Restart to update' : location === 'open' ? 'Open installed copy' :
    location ? 'Install SOPs' : welcome ? 'App updates' : ''
  if (!title) return null
  return <button className={'button update-notice ' + (ready || location ? '' : 'quiet')}
    onClick={updates.show} aria-label={title} title={title}>
    {ready ? <RotateCw size={15}/> : <Download size={15}/>}<span>{title}</span>
  </button>
}

const locations = {
  open: ['Open installed copy', 'You already have this version or a newer copy in Applications. Open it to receive automatic updates.'],
  copy: ['Install in Applications', 'Keep SOPs in Applications so it can update itself. Your original download will stay where it is.'],
  replace: ['Replace older copy', 'An older version of SOPs is in Applications. Replace it with this version and open it to receive automatic updates.'],
  inspect: ['Show in Finder', 'There’s another copy in Applications that SOPs can’t verify. Check it in Finder before installing.']
}

export function AppUpdates({updates, install}: {updates: Updates, install: () => void}) {
  const {app, ready, close, phase, error, check, checked, configure, track, automatic, progress} = updates
  if (!updates.open) return null
  const location = app?.location && locations[app.location]
  const busy = phase === 'checking' || phase === 'downloading' || phase === 'installing'
  const status = phase === 'checking' ? 'Checking for updates…' :
    phase === 'downloading' ? 'Downloading update' + (progress === null ? '…' : ' · ' + progress + '%') :
    phase === 'installing' ? 'Saving your work and restarting…' :
    ready ? 'SOPs ' + ready.version + ' is ready' :
    phase === 'current' ? 'You’re up to date' : ''
  return <Dialog title={location ? 'Use SOPs from Applications' : 'App updates'}
    intro={app && (location ? 'Running version ' : 'Installed version ') + app.version} close={close} error={error}
    actions={<>
      <button className="button quiet" onClick={close} disabled={phase === 'installing'}>
        {ready || location ? 'Later' : 'Done'}</button>
      {(ready || location) && <button className="button primary" onClick={install} disabled={busy}>
        {location ? location[0] : 'Restart to update'}</button>}
      {!location && !ready && app?.installation === 'automatic' &&
        <button className="button primary" onClick={() => void check()} disabled={busy}>Check for updates</button>}
    </>}>
    {location && <p>{location[1]}</p>}
    {app?.installation === 'packageManager' &&
      <p>Install the latest DEB or RPM with your Linux package manager. For automatic downloads, use the AppImage edition.</p>}
    {app?.installation === 'development' && <p>Update checks are off in development and disposable profiles.</p>}
    {status && <div role="status" className="update-status">
      {!busy && <CheckCircle2 size={18}/>}<strong>{status}</strong>
      {phase === 'downloading' && <progress aria-label="Download progress" max={100} value={progress ?? undefined}/>}
    </div>}
    {ready?.notes && <div className="release-notes"><h3>What’s new</h3><p>{ready.notes}</p></div>}
    {(ready || (location && app?.location !== 'inspect')) &&
      <p>SOPs will save your private edits and reopen your document. Nothing will be applied or shared.</p>}
    {app?.installation === 'automatic' && <>
      {(status || error) && <hr/>}
      <details className="update-options" open={!ready}>
        <summary>Update settings</summary>
        <div className="stack">
          <label className="check">
            <input type="checkbox" checked={automatic} disabled={phase === 'installing'}
              onChange={e => configure('automatic', String(e.target.checked))}/>
            <span><strong>Download updates automatically</strong>
              <small>Check GitHub when SOPs opens and once a day while it’s open. You choose when to restart.</small></span>
          </label>
          <div className="row between">
            <strong>Release channel</strong>
            <Select label="Release channel" value={track} onChange={v => configure('track', v)} disabled={busy}>
              <option value="stable">Stable</option><option value="preview">Preview</option>
            </Select>
          </div>
          {track === 'preview' && <small>Get early builds and stable releases. Early builds may have bugs.</small>}
          {checked && <small>Last checked {checked.toLocaleString(undefined, {dateStyle:'medium', timeStyle:'short'})}</small>}
        </div>
      </details>
    </>}
  </Dialog>
}
