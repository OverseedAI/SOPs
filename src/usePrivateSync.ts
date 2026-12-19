import { useCallback, useEffect, useRef, useState } from 'react'
import { call, problem, type Setup, type Summary, type SyncReport } from './api'
import { useSkillActivity } from './useSkillActivity'

type Result = {device: string, report?: SyncReport, error?: string}

export function usePrivateSync(
  setup: Setup | null | undefined,
  paused: boolean,
  reload: () => Promise<Summary>,
  refreshDraft: () => Promise<void>
) {
  const device = setup?.cloud && !setup.cloud.pending ? setup.cloud.device : undefined
  const enabled = !!device && !!setup?.sync?.enabled
  const applied = setup?.cloud?.applied ?? 0
  const queued = !!setup?.sync?.queued
  const withdrawing = !!setup?.cloud?.withdrawingSkillReport
  const queueKey = queued ? setup?.lastRevision : null
  const [result, setResult] = useState<Result>()
  const [running, setRunning] = useState(false)
  const inFlight = useRef(false)
  const lastCheck = useRef(0)
  const lastQueue = useRef<string | null>(null)
  const failures = useRef(0)

  useEffect(() => {
    lastCheck.current = 0
    lastQueue.current = null
    failures.current = 0
  }, [device, enabled])

  useEffect(() => {
    setResult(undefined)
  }, [device, enabled, applied, setup?.sync?.ready, setup?.lastRevision])

  const run = useCallback(async () => {
    if (!device || !enabled || inFlight.current) return undefined
    inFlight.current = true
    lastCheck.current = Date.now()
    lastQueue.current = queueKey ?? null
    setRunning(true)
    try {
      const report = await call('cloudSync', {device})
      if (withdrawing || report.state === 'published' || report.state === 'received' || report.state === 'off'
        || (report.state === 'current' && (report.head !== applied || queued))) {
        await reload()
        await refreshDraft()
      }
      failures.current = 0
      setResult({device, report})
      return report
    } catch (error) {
      failures.current++
      setResult({device, error: problem(error)})
      return undefined
    } finally {
      inFlight.current = false
      setRunning(false)
    }
  }, [device, enabled, applied, queued, queueKey, reload, refreshDraft, withdrawing])

  useEffect(() => {
    if (!enabled || paused || running) return
    const retry = () => { void run() }
    const focus = () => {
      if (Date.now() - lastCheck.current >= 15000) retry()
    }
    const interval = Math.min(300000, 60000 * 2 ** Math.max(0, failures.current - 1))
    const pending = queueKey && queueKey !== lastQueue.current
    const delay = pending ? 100 : Math.max(100, lastCheck.current + interval - Date.now())
    const timer = window.setTimeout(retry, delay)
    window.addEventListener('focus', focus)
    window.addEventListener('online', retry)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener('focus', focus)
      window.removeEventListener('online', retry)
    }
  }, [enabled, paused, running, run, queueKey, result])

  const latest = enabled && result?.device === device ? result : undefined
  const report = latest?.report
  const skills = useSkillActivity(setup,report,paused)
  const needsReview = report?.state === 'review' && report.head >= applied
  const label = running ? 'Syncing…' : needsReview ? 'Review needed' : latest?.error
    ? 'Needs attention' : queued ? 'Waiting to sync' : enabled ? setup?.sync?.ready ? 'Automatic' : 'Finish setup' : ''
  return {run, running, report, error: latest?.error, needsReview, label, skills}
}
