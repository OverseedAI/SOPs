import { useCallback, useEffect, useRef, useState } from 'react'
import { call, problem, type Setup, type SkillActivity, type SyncReport } from './api'
import { skillSnapshot } from './skillSnapshot'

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

  const [,updateTime] = useState(0)
  const latest = Math.max(version ?? 0,report?.head ?? 0)
  const {data,nextExpiry} = skillSnapshot(snapshot?.device === device ? snapshot : undefined,latest,Date.now()/1000)
  useEffect(()=>{
    if (!Number.isFinite(nextExpiry)) return
    const tick = () => updateTime(t=>t+1)
    const timer = window.setTimeout(tick,Math.max(0,Math.ceil(nextExpiry*1000-Date.now())))
    window.addEventListener('focus',tick)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener('focus',tick)
    }
  },[nextExpiry])
  const incoming = data?.requests.filter(r=>setup?.cloud?.skillReporting && r.target === device && r.decision==='pending') ?? []
  return {data,incoming,device,refresh,error,busy}
}
