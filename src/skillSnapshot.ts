import type { SkillActivity } from './api'

const day = 24 * 60 * 60

export function skillSnapshot(snapshot:SkillActivity | undefined, latest:number, now:number) {
  let nextExpiry = Infinity
  if (!snapshot) return {data:undefined,nextExpiry}

  function activeUntil(expiry:number) {
    if (expiry <= now) return false
    nextExpiry = Math.min(nextExpiry,expiry)
    return true
  }

  const current = snapshot.head >= latest
  const requests = current ? snapshot.requests.filter(r=>activeUntil(r.created+day)) : []
  const computers = snapshot.computers.map(computer=>{
    if (!computer.updated || !activeUntil(computer.updated+7*day)) {
      return {...computer,updated:null,version:null,agents:[],stale:true}
    }
    const stale = computer.stale || !current || !activeUntil(computer.updated+15*60)
    return {...computer,stale}
  })
  const data = {...snapshot,requests,computers,ready:current && snapshot.ready}
  return {data,nextExpiry}
}
