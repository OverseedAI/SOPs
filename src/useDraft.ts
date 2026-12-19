import { useCallback, useEffect, useRef, useState } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { call, finishChanges, type Source, problem } from './api'

export type Draft = Source & { dirty: boolean, external?: Source }

export function useDraft(onSave: (doc: Source) => void, report: (message: string) => void) {
  const [doc, setDoc] = useState<Draft>()
  const [saving, setSaving] = useState(false)
  const active = useRef<Draft | undefined>(undefined)
  const savingNow = useRef<Promise<void> | null>(null)
  const saveTimer = useRef<number | null>(null)
  const requestId = useRef(0)
  const leaving = useRef(false)
  const beforeLeave = useRef<(() => Promise<void>) | null>(null)

  const present = useCallback((next: Draft) => {
    active.current = next
    setDoc(next)
  }, [])

  const stopTimer = () => {
    if (saveTimer.current != null) window.clearTimeout(saveTimer.current)
    saveTimer.current = null
  }

  const save = useCallback(async () => {
    stopTimer()
    if (savingNow.current) await savingNow.current
    while (active.current?.dirty) {
      const current = active.current
      if (current.external || current.conflict) throw new Error('Compare the two versions before leaving this document.')
      if (savingNow.current) {
        await savingNow.current
        continue
      }
      setSaving(true)
      const persist = async () => {
        try {
          const [saved] = await call('save', { edits: [{ id: current.id, version: current.version, text: current.text }] })
          const latest = active.current
          if (latest?.id === current.id) present({ ...saved, dirty: latest.text !== saved.text, text: latest.text })
          onSave(saved)
        } catch (err) {
          const latest = active.current
          const external = await call('document', {id:current.id}).catch(() => undefined)
          if (latest?.id === current.id && external && external.version !== current.version) present({ ...latest, external })
          throw err
        } finally {
          savingNow.current = null
          setSaving(false)
        }
      }
      savingNow.current = persist()
      await savingNow.current
    }
  }, [present,onSave])

  const change = useCallback((text: string) => {
    if (!active.current) return
    present({ ...active.current, dirty: true, text })
    stopTimer()
    saveTimer.current = window.setTimeout(() => { save().catch(err => report(problem(err))) }, 480)
  }, [present,save,report])

  const load = useCallback(async (id: string) => {
    const ticket = ++requestId.current
    await save()
    const source = await call('document', {id})
    if (ticket === requestId.current && !active.current?.dirty) present({...source, dirty: false})
  }, [present,save])

  const replace = useCallback((source: Source) => {
    stopTimer()
    present({...source, dirty:false})
    onSave(source)
  }, [onSave,present])

  const refresh = useCallback(async () => {
    const before = active.current
    if (!before || savingNow.current) return
    const next = await call('document', { id: before.id })
    const latest = active.current
    if (before !== latest || before.version === next.version || savingNow.current) return
    if (latest.dirty) present({ ...latest, external: next })
    else {
      present({ ...next, dirty: false })
      onSave(next)
    }
  }, [present,onSave])

  const leave = useCallback(async (action: () => Promise<void>) => {
    if (leaving.current) return
    leaving.current = true
    try {
      await beforeLeave.current?.()
      await save()
      await finishChanges()
      await save()
      await action()
    } catch (err) {
      leaving.current = false
      throw err
    }
  }, [save])

  useEffect(() => {
    const check = () => { refresh().catch(err => report(problem(err))) }
    const blur = () => { save().catch(err => report(problem(err))) }
    const interval = window.setInterval(() => {
      if (document.hasFocus() && !document.querySelector('dialog[open]') && !active.current?.dirty) check()
    }, 5000)
    const windowHandle = getCurrentWindow()
    const unlisten = windowHandle.onCloseRequested(event => {
      event.preventDefault()
      void leave(() => windowHandle.destroy()).catch(err => report(problem(err)))
    })
    window.addEventListener('focus', check)
    window.addEventListener('blur', blur)
    return () => {
      stopTimer()
      void unlisten.then(release => release())
      window.removeEventListener('focus', check)
      window.removeEventListener('blur', blur)
      window.clearInterval(interval)
    }
  }, [refresh,save,report,leave])

  return {doc, change, load, save, saving, replace, refresh, leave, beforeLeave}
}
