import { useCallback, useEffect, useRef, useState } from 'react'
import { call, problem, type Setup, type SkillActivity, type SyncReport } from './api'

export function useSkillActivity(setup:Setup | null | undefined, report:SyncReport | undefined, paused:boolean) {
  const device = setup?.cloud && !setup.cloud.pending ? setup.cloud.device : undefined
  const automatic = setup?.sync?.enabled && setup.cloud?.skillReporting
  const version = setup?.cloud?.applied
  const revision = setup?.lastRevision
  const [snapshot,setSnapshot] = useState<SkillActivity>()
  const [error,setError] = useState('')
  const [busy,setBusy] = useState(false)
  const serial = useRef(0)
  const last = useRef<{report?:SyncReport, revision?:string | null}>({})

  useEffect(() => {
    serial.current++
    setSnapshot(undefined)
    setBusy(false)
    setError('')
    last.current = {}
  },[device])

  const refresh = useCallback(async (publish = false) => {
    if (!device) return
    const seq = ++serial.current
    setBusy(true)
    setError('')
    try {
      const data = await call('skillActivity', {device,report:publish})
      if (seq === serial.current) setSnapshot(data)
    } catch (reason) {
      if (seq === serial.current) setError(problem(reason))
    } finally {
      if (seq === serial.current) setBusy(false)
    }
  },[device])

  useEffect(() => {
    if (!automatic || !version || paused || !report || report.head !== version || report.state === 'review') return
    if (last.current.report === report && last.current.revision === revision) return
    last.current = {report,revision}
    void refresh(true)
  },[automatic,version,paused,report,revision,refresh])

  const data = snapshot?.device === device ? snapshot : undefined
  const incoming = data?.requests.filter(r=>setup?.cloud?.skillReporting && r.target === device && r.decision==='pending') ?? []
  return {data,incoming,device,refresh,error,busy}
}
