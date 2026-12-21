import { useId, useState } from 'react'
import { ChevronDown, FileMinus2, FilePen, FilePlus2, Package, Search } from 'lucide-react'
import type { Change } from '../api'
import type { Bundle, Destination, SkillFileChange } from '../reviewFiles'
import { Diff } from './Diff'
import './skillReview.css'

function operation(change: Change) {
  return change.after === null ? 'Remove' : change.before === null ? 'Create' : 'Update'
}

const icons = { Create: FilePlus2, Update: FilePen, Remove: FileMinus2 }

function FileCounts({ files }: { files: SkillFileChange[] }) {
  const counts = { Create: 0, Update: 0, Remove: 0 }
  for (const file of files) counts[operation(file.change)]++
  return <span className="skill-file-counts">
    {counts.Create > 0 && <span>{counts.Create} new {counts.Create === 1 ? 'file' : 'files'}</span>}
    {counts.Update > 0 && <span>{counts.Update} {counts.Update === 1 ? 'file' : 'files'} to update</span>}
    {counts.Remove > 0 && <span className="danger">{counts.Remove} {counts.Remove === 1 ? 'file' : 'files'} to remove</span>}
  </span>
}

function FileBrowser({ destination, skill }: { destination: Destination, skill: string }) {
  const [query, setQuery] = useState('')
  const [path, setPath] = useState('')
  const group = useId()
  const { files } = destination
  const filter = query.trim().toLowerCase()
  const matches = files.filter(file => file.name.toLowerCase().includes(filter))
  const selected = matches.find(file => file.change.path === path) ?? matches[0]
  const label = skill + ' in ' + destination.name
  return <div className={'skill-browser' + (files.length === 1 ? ' single' : '')}>
    {files.length > 1 && <div className="skill-browser-nav">
      {files.length > 5 && <label className="search-field">
        <Search size={15} aria-hidden="true"/>
        <input type="search" placeholder="Find a file" aria-label={'Find a file for ' + label}
          value={query} onChange={event => { setPath(''); setQuery(event.target.value) }}/>
      </label>}
      <div className="skill-browser-list" role="radiogroup" aria-label={'Files for ' + label}>
        {matches.map(file => {
          const verb = operation(file.change)
          const Icon = icons[verb]
          return <label key={file.change.path} className={file === selected ? 'selected' : ''}>
            <input className="sr" type="radio" name={group} checked={file === selected}
              onChange={() => setPath(file.change.path)}/>
            <Icon className={verb === 'Remove' ? 'danger' : ''} aria-hidden="true" size={15}/>
            <span className="sr">{verb} </span><span>{file.name}</span>
          </label>
        })}
      </div>
    </div>}
    {selected ? <div className="skill-comparison">
      <div className="skill-comparison-path"><strong>{operation(selected.change)}</strong> <code>
        {selected.change.kind === 'source' && selected.name !== 'SKILL.md.disabled' ? selected.change.id : selected.change.path}
      </code></div>
      <Diff key={selected.change.path} before={selected.change.before} after={selected.change.after}/>
    </div> : <p className="muted" role="status">No files match your search.</p>}
  </div>
}

export function SkillReview({ bundle, showLibraryHint }: { bundle: Bundle, showLibraryHint: boolean }) {
  const [expanded, setExpanded] = useState<string>()
  const { skill, destinations } = bundle
  const library = destinations.get('')
  const main = library?.files.find(file => file.name === 'SKILL.md')?.change
  const switching = main && library?.files.some(file => file.name === 'SKILL.md.disabled')
  const onlyLibrary = showLibraryHint && main?.before === null && destinations.size === 1
  return <section className="skill-review" aria-label={'Skill ' + skill}>
    <div className="skill-review-heading">
      <Package size={18} aria-hidden="true"/>
      <h3>{skill}</h3>
      <small>{switching ? main.after === null ? 'Disable skill' : 'Enable skill' :
        main?.after === null ? 'Remove skill' : main?.before === null ? 'New skill' :
        library ? 'Skill changes' : 'Skill copies'}</small>
    </div>
    {[...destinations].map(([key, destination]) => {
      const open = expanded === key
      const count = destination.files.length
      return <div key={key} className="skill-destination">
        <button type="button" className="skill-destination-toggle" aria-expanded={open}
          onClick={() => setExpanded(open ? undefined : key)}>
          <strong>{destination.name}</strong>
          <FileCounts files={destination.files}/>
          <span className="skill-disclosure">{open ? 'Hide' : 'View'} {count === 1 ? 'file' : 'files'}
            <ChevronDown size={16} aria-hidden="true"/>
          </span>
        </button>
        {open && <FileBrowser destination={destination} skill={skill}/>}
      </div>
    })}
    {onlyLibrary && <p className="skill-library-only">No app copies will be added. To add one, use <strong>Choose agents</strong> in Skills.</p>}
  </section>
}
