import { useDesk } from '../desk'
import { call, toggle, type Options, type Skill } from '../api'
import { Alert, Dialog, useAction, useLoad } from './Controls'

export function SkillSwitch({skill}: {skill: Skill}) {
  const {setup, task, draft, show} = useDesk()
  return <button type="button" className="skill-switch" role="switch" aria-checked={!skill.disabled}
    aria-label={'Enable ' + skill.name} disabled={!!setup.readOnly}
    onClick={() => task(async () => {
      await draft.save()
      show({type:'switchSkill', skill})
    })}>
    <span aria-hidden="true"/>{skill.disabled ? 'Disabled' : 'Enabled'}
  </button>
}

export function SwitchSkill({skill}: {skill: Skill}) {
  const {setup, show, reload, notify, sync} = useDesk()
  const enabled = skill.disabled
  const options: Options = {action:'apply', targets:[], overwrite:[], skill:{mode:'switch', id:skill.id, enabled}}
  const {data:plan, busy, error, refresh} = useLoad(() => call('review', {options}), [skill.id, enabled])
  const save = useAction()
  const verb = enabled ? 'Enable' : 'Disable'
  const close = () => { if (!save.busy) show() }
  const apps = new Set(plan?.sharedLinks[skill.id])
  for (const change of plan?.changes ?? []) if (change.kind === 'skill') apps.add(change.id)
  const names = setup.agents.filter(app => apps.has(app.id)).map(app => app.name)
  const blocked = !plan || busy || save.busy || !!plan.blocked.length || !plan.changes.length
  const confirm = () => save.act(async () => {
    if (blocked) return
    const result = await call('apply',{ options:plan.options, token:plan.token })
    await reload()
    show()
    notify(result.result)
    if (setup.cloud?.skillReporting && setup.sync?.enabled) void sync.skills.refresh(true)
  })
  return <Dialog title={verb+' '+skill.name+'?'} close={close} error={error || save.error} actions={<>
    <button className="button" onClick={close} disabled={save.busy}>Cancel</button>
    {error || save.error ? <button className="button primary" onClick={() => {save.setError(''); refresh()}}>Check again</button> :
      <button className="button primary" onClick={confirm} disabled={blocked}>{verb} skill</button>}
  </>}>
    <p>{enabled ? 'Agents can discover this skill again. SOPs will reuse its saved assignments.' :
      'The skill stays in your library with all its files and agent assignments. You can enable it again at any time.'}</p>
    {busy ? <p role="status">Checking assignments…</p> :
      plan?.blocked.length ? plan.blocked.map(issue => <Alert key={issue}>{issue}</Alert>) :
      plan && <div className="note-box mini-stack">
        <strong>{enabled ? 'Restore access' : 'Pause access'}</strong>
        <p>Shared library{names.length > 0 && ' · ' + names.join(', ')}</p>
        <small>SOPs changes the entry filename to <code>{enabled ? 'SKILL.md' : 'SKILL.md.disabled'}</code>. Existing links and private drafts stay in place.</small>
      </div>}
    <small>Agents may need a new session to see the change. Separate copies outside SOPs are unaffected.</small>
    {setup.external && <small>Other tools that sync the setup folder can share this change.</small>}
  </Dialog>
}

export function SkillAssignments({skill, direct, selected, choose, locked}: {
  skill: Skill, direct?: string[], selected: string[], choose: (apps: string[]) => void, locked: boolean
}) {
  const {setup, info, show} = useDesk()
  const apps = setup.agents.filter(agent => agent.enabled && agent.skills)
  const linked = direct ?? skill.copies.filter(copy => copy.status === 'Shared link').map(copy => copy.app)
  const choices = apps.filter(app => !linked.includes(app.id))
  const all = choices.every(app => selected.includes(app.id))
  if (skill.disabled) return <p className="note-box">This skill will stay disabled. Enable it to change its agents.</p>
  return <section className="mini-stack" aria-label="Skill assignments">
    <div className="row between wrap">
      <h3>Agents for {skill.name} on this {info.platform}</h3>
      {choices.length > 1 && <button className="link" disabled={locked}
        onClick={() => choose(all ? [] : choices.map(app => app.id))}>{all ? 'Clear selection' : 'Select all'}</button>}
    </div>
    {choices.length > 0 && <div className="row wrap app-options">
      {choices.map(app => <label className="check" key={app.id}>
        <input type="checkbox" checked={selected.includes(app.id)} disabled={locked}
          onChange={() => choose(toggle(selected,app.id))}/>{app.name}
      </label>)}
    </div>}
    {linked.length > 0 && <small>Already linked · {setup.agents.filter(app => linked.includes(app.id)).map(app => app.name).join(', ')}</small>}
    {!apps.length && <button className="link" disabled={locked} onClick={() => show({type:'agents'})}>Connect an agent with a skills folder</button>}
    {choices.length > 0 && <small role="status">{selected.length ?
      'SOPs will keep a copy for each selected agent.' :
      'No managed copies selected. Agents that read the shared library can still find this skill.'}</small>}
  </section>
}
