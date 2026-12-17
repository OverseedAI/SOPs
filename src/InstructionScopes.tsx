import { useEffect, useId, useRef, useState } from 'react'
import { BookOpen, Check, ChevronDown, ChevronRight, Minus, Plus, ShieldCheck } from 'lucide-react'
import { policy, shared, type Section, type Setup } from './api'
import { useDesk } from './desk'

const guideKey = 'sops.instructionGuide.seen'
let seenThisSession = false

function firstPreview() {
  if (seenThisSession) return false
  try { return !localStorage.getItem(guideKey) }
  catch { return true }
}

export function computerName(host: string, setup: Setup, platform: string) {
  return host === setup.host ? 'this ' + platform : host
}

export function scopeLabel(id: string, setup: Setup, platform: string) {
  if (id === shared) return 'All apps on all computers'
  if (id === policy) return 'Coding memory policy'
  const [folder, name, file] = id.split('/')
  const app = (key: string) => setup.agents.find(a => a.id === key)?.name ?? key
  if (folder === 'agents') return app(name) + ' on all computers'
  if (folder !== 'hosts') return id
  const place = computerName(name, setup, platform)
  return file === 'host.md' ? 'All apps on ' + place : app(file.slice(0, -3)) + ' on ' + place + ' only'
}

export function scopeException(section: Section, setup: Setup) {
  if (section.source !== shared && !section.source.endsWith('/host.md')) return
  const excluded = setup.agents.filter(app => !section.apps.includes(app.id))
  return excluded.length ? 'Except ' + excluded.map(app => app.name).join(', ') : undefined
}

function excerpt(section: Section, setup: Setup) {
  const {text} = section
  const exception = scopeException(section, setup)
  if (!text.trim()) return exception ? 'Add instructions · ' + exception : 'Add instructions'
  if (exception) return exception
  const line = text.match(/^[ \t]*[^#\s][^\r\n]*/m)?.[0]
  return line?.replace(/^\s*(?:[-*+]\s+)?/, '') || 'Open instructions'
}

function exampleTargets(setup: Setup, agent: string, host: string, platform: string, sections: Section[]) {
  const sharedApps = sections.find(s => s.source === shared)?.apps
  const candidates = setup.agents.filter(a => a.id === agent || !sharedApps || sharedApps.includes(a.id))
  const primary = candidates.find(a => a.id === agent)
  const other = candidates.find(a => a.id === 'codex' && a.id !== agent)
    ?? candidates.find(a => a.id === 'claude' && a.id !== agent)
    ?? candidates.find(a => a.id !== agent)
  const apps = [primary, other].filter(a => a !== undefined)
  if (other?.id === 'codex') apps.reverse()
  const alternate = setup.hosts.length === 2 ? setup.hosts.find(h => h !== setup.host) : undefined
  const second = host === setup.host ? alternate : host
  const computers = [{id: setup.host, name: 'This ' + platform}, {id: second, name: second ?? 'Another computer'}]
  return computers.map(computer => ({
    ...computer,
    apps: apps.map(app => ({
      name: app.name,
      matches: (section: Section) => section.apps.includes(app.id)
        && (!section.source.startsWith('hosts/') || section.source.split('/')[1] === computer.id)
    }))
  }))
}

type Example = ReturnType<typeof exampleTargets>

function ScopeIcon({section, example}: {section: Section, example: Example}) {
  if (section.source === policy) return <ShieldCheck size={19} aria-hidden="true"/>
  return <svg className="scope-icon" width="19" height="19" viewBox="0 0 24 24" aria-hidden="true">
    {example.map((computer, column) => computer.apps.map((app, row) =>
      <rect key={column * 2 + row} x={2 + column * 12} y={2 + row * 12} width="8" height="8" rx="2.3"
        className={app.matches(section) ? 'included' : undefined}/>))}
  </svg>
}

function explanation(section: Section, setup: Setup, platform: string) {
  if (section.source === policy) return 'The memory policy applies to ' +
    setup.agents.filter(a => section.apps.includes(a.id)).map(a => a.name).join(', ') + '.'
  if (section.source === shared) return 'Shared instructions come first. The + signs show what the app reads next.'
  const [folder, name, file] = section.source.split('/')
  if (folder === 'agents') {
    const app = setup.agents.find(a => a.id === name)?.name ?? name
    return 'Only ' + app + ' gets these instructions. They follow the app from one computer to another.'
  }
  if (file === 'host.md') return 'These instructions stay on ' + computerName(name, setup, platform) + '. You can switch apps and keep them.'
  return 'Both the app and computer must match. Switch either one and these instructions no longer apply.'
}

function ScopeGuide({example, section}: {example: Example, section: Section}) {
  const {setup, info} = useDesk()
  return <div className="scope-example">
    <div className="scope-computers" aria-hidden="true">
      {example.map((computer, i) => <div className="scope-computer" key={i}>
        <div className="scope-screen">
          {computer.apps.map((app, row) => <div key={row} className={app.matches(section) ? 'included' : undefined}>
            <span>{app.name}</span>
            {app.matches(section) ? <Check size={15}/> : <Minus size={15}/>}
          </div>)}
        </div>
        <div className={i === 0 ? 'laptop-base' : 'desktop-base'}/>
        <strong>{computer.name}</strong>
      </div>)}
    </div>
    <p className="hint">{explanation(section, setup, info.platform)}</p>
  </div>
}

export function InstructionScopes({sections, open}: {sections: Section[], open: (source: string) => void}) {
  const {agent, host, setup, info, draft, pageTo} = useDesk()
  const [expanded, setExpanded] = useState(firstPreview)
  const [pointed, setPointed] = useState<string>()
  const guideId = useId()
  const guide = useRef<HTMLDivElement>(null)
  const scrollToGuide = useRef(false)
  const current = sections.find(s => s.source === draft.doc?.id)
  const example = exampleTargets(setup, agent, host, info.platform, sections)
  const illustrated = sections.find(s => s.source === pointed) ?? current ?? sections[0]
  const count = sections.filter(s => s.text.trim()).length
  useEffect(() => {
    if (!expanded || !illustrated) return
    if (!seenThisSession) {
      seenThisSession = true
      try { localStorage.setItem(guideKey, '1') } catch {}
    }
    if (scrollToGuide.current) {
      scrollToGuide.current = false
      guide.current?.scrollIntoView({block:'nearest'})
    }
  }, [expanded, illustrated])
  if (!illustrated) return null
  return <>
    <div className="layer-list" role="group" aria-label="Instructions in reading order"
      onMouseLeave={() => setPointed(undefined)} onBlur={() => setPointed(undefined)}>
      {sections.map((section, i) => {
        const label = scopeLabel(section.source, setup, info.platform)
        return <button key={section.source} type="button" aria-current={section === current || undefined}
          className="layer"
          onMouseEnter={() => setPointed(section.source)} onFocus={() => setPointed(section.source)}
          onClick={() => open(section.source)}>
          {i > 0 && <span className="scope-plus" aria-hidden="true"><Plus size={11}/></span>}
          <ScopeIcon section={section} example={example}/>
          <span className="grow">
            <strong>{label}</strong>
            <small>{excerpt(section, setup)}</small>
          </span>
          <ChevronRight size={15} aria-hidden="true"/>
        </button>
      })}
    </div>
    {!current && <p className="hint" role="status">The open document doesn’t apply to this preview.</p>}
    <button className="button full read-together" onClick={() => pageTo('preview')}>
      <BookOpen size={16} aria-hidden="true"/>{count > 1 ? 'Read all ' + count + ' together' : 'Preview instructions'}
    </button>
    <div className="scope-guide" ref={guide}>
      <div className="row between">
        <button className="link" aria-expanded={expanded} aria-controls={guideId} onClick={() => {
          scrollToGuide.current = !expanded
          setExpanded(!expanded)
        }}>
          Who gets this? <ChevronDown size={15} aria-hidden="true"/>
        </button>
        {expanded && <small>Example</small>}
      </div>
      <div hidden={!expanded} id={guideId} aria-live="polite">
        {expanded && <ScopeGuide example={example} section={illustrated}/>}
      </div>
    </div>
  </>
}
