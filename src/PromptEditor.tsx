import { useLayoutEffect, useRef, useState } from 'react'
import { problem, type PromptChange, type PromptEdit, type PromptLibrary } from './api'
import { Dialog } from './components/Controls'
import { useDesk } from './desk'

export const blankPrompt: PromptEdit = { id: null, title: '', text: '' }

export const shortsExample: PromptEdit = {
  id: null,
  title: 'Find a Short in a longer video',
  text: `Read the timecoded transcript I provide. Find one 25–45 second clip that makes sense to someone who hasn’t seen the full video.

Open with a line that creates curiosity. Keep only the context needed to follow the idea, then end on a clear payoff. Use the speaker’s exact words and keep their meaning intact.

Give me the in and out timecodes for each cut, the trimmed transcript, and one short line of on-screen text for the opening.

If the transcript or timecodes are missing, ask me for them first.`,
}

type EditorProps = {
  initial: PromptEdit
  saved: PromptEdit
  recovered: boolean
  change: (request: PromptChange) => Promise<PromptLibrary>
  done: (id?: string) => void
}

export function PromptEditor({initial, saved, recovered, change, done}: EditorProps) {
  const {draft, report} = useDesk()
  const [edit, setEdit] = useState(initial)
  const [confirming, setConfirming] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const finishing = useRef<Promise<void> | null>(null)
  const lastCheckpoint = useRef<PromptEdit | null>(recovered ? initial : null)
  const writing = useRef<Promise<PromptLibrary> | null>(null)
  const dirty = edit.title !== saved.title || edit.text !== saved.text
  const changed = dirty && (recovered || edit !== initial)
  const ready = dirty && edit.title.trim() && edit.text.trim()

  useLayoutEffect(() => {
    const checkpoint = async () => {
      if (finishing.current) return finishing.current
      const next = changed ? edit : null
      if (!writing.current && lastCheckpoint.current === next) return
      const task = change({kind:'checkpoint', edit:next})
      writing.current = task
      try {
        await task
        lastCheckpoint.current = next
        if (writing.current === task) setError('')
      } catch (err) {
        if (writing.current === task) setError(problem(err))
        throw err
      } finally {
        if (writing.current === task) writing.current = null
      }
    }
    draft.beforeLeave.current = checkpoint
    const timer = window.setTimeout(() => { void checkpoint().catch(() => undefined) }, 480)
    return () => {
      window.clearTimeout(timer)
      draft.beforeLeave.current = null
    }
  }, [draft.beforeLeave, edit, changed, change])

  function finish(save: boolean) {
    if (finishing.current || (save && !ready)) return
    setBusy(true)
    setError('')
    const run = async () => {
      if (save) {
        const next = await change({kind:'save', edit})
        done(edit.id ?? next.items[0].id)
      } else {
        if (lastCheckpoint.current || writing.current) {
          try {
            await change({kind:'checkpoint',edit:null})
          } catch (err) {
            report('Couldn’t clear the saved edit. It may reappear when you reopen Prompts. ' + problem(err))
          }
        }
        done()
      }
    }
    finishing.current = run()
    void finishing.current.catch(err => {
      setError(problem(err))
      setBusy(false)
      finishing.current = null
    })
  }

  function close() {
    if (busy) return
    if (confirming) setConfirming(false)
    else if (changed) setConfirming(true)
    else if (!recovered && edit === initial) done()
    else finish(false)
  }

  function update(next: PromptEdit) {
    setEdit(next)
    setConfirming(false)
  }

  return <Dialog title={edit.id ? 'Edit prompt' : 'New prompt'} close={close} error={error}
    actions={confirming ? <>
      <strong role="alert" className="grow">Discard this edit?</strong>
      <button className="button" onClick={close} disabled={busy}>Keep editing</button>
      <button className="button danger" onClick={() => finish(false)} disabled={busy}>Discard</button>
    </> : <>
      <button className="button" onClick={close} disabled={busy}>Cancel</button>
      <button className="button primary" onClick={() => finish(true)} disabled={!ready || busy}>Save prompt</button>
    </>}>
    <div className="prompt-fields stack" onKeyDown={event => {
      if (!(event.metaKey || event.ctrlKey) || event.nativeEvent.isComposing || confirming) return
      if (event.key === 'Enter' || event.key.toLowerCase() === 's') {
        event.preventDefault()
        finish(true)
      }
    }}>
      {recovered && <p role="status" className="muted">You have an unfinished edit. Pick up where you left off.</p>}
      <label className="field">Title
        <input data-focus={!edit.id || undefined} value={edit.title} maxLength={120} disabled={busy} placeholder="Give it a name you’ll remember"
          onChange={e => update({...edit, title:e.target.value})}/>
      </label>
      <label className="field">Prompt
        <textarea data-focus={edit.id || undefined} value={edit.text} disabled={busy} rows={9} placeholder="Write or paste your prompt…"
          onChange={e => update({...edit, text:e.target.value})}/>
      </label>
      <p className="hint">Saved only in this SOPs setup on this computer. It won’t appear in agent skills or instructions.</p>
    </div>
  </Dialog>
}
