import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ArrowLeft, ArrowUpRight, Check, ChevronLeft, Clapperboard, Copy, Ellipsis, Pin, PinOff, Plus, Search, Trash2, X } from 'lucide-react'
import { call, type PromptApp, type PromptChange, type PromptEdit, type PromptItem, type PromptLibrary } from './api'
import { Alert, Dialog, Menu, useAction, useLoad } from './components/Controls'
import { useDesk } from './desk'
import { blankPrompt, PromptEditor, shortsExample } from './PromptEditor'
import './library.css'
import './prompts.css'

type Selection = { selected?: string, select: (id?: string) => void }

export default function Prompts(props: Selection) {
  const {data, error, refresh} = useLoad(() => call('prompts'), [])
  if (error) return <main className="boot"><Alert>{error}</Alert><button className="button" onClick={refresh}>Try again</button></main>
  if (!data) return <main className="boot" role="status">Opening prompts…</main>
  return <Collection {...props} initial={data}/>
}

function Collection({initial, selected, select}: Selection & {initial: PromptLibrary}) {
  const [library, setLibrary] = useState(initial)
  const [edit, setEdit] = useState<PromptEdit | null>(initial.draft)
  const [query, setQuery] = useState('')
  const [trash, setTrash] = useState(false)
  const [listOpen, setListOpen] = useState(!selected)
  const [deleting, setDeleting] = useState<PromptItem>()
  const search = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const version = useRef(initial.version)
  const tail = useRef(Promise.resolve())
  const {act, error, busy, setError} = useAction()
  const {data: apps} = useLoad(() => call('promptApps'), [])
  const change = useCallback((request: PromptChange) => {
    const pending = tail.current.then(async () => {
      const result = await call('changePrompt', {version:version.current, change:request})
      version.current = result.version
      setLibrary(result)
      return result
    })
    tail.current = pending.then(() => undefined, () => undefined)
    return pending
  }, [])

  const hasItems = library.items.some(p => !p.trashed)
  const hasTrash = library.items.some(p => p.trashed)
  const matches = useMemo(() => {
    const term = query.trim().toLowerCase()
    return library.items.filter(p => p.trashed === trash &&
      (!term || p.title.toLowerCase().includes(term) || p.text.toLowerCase().includes(term)))
      .sort((a,b) => Number(b.pinned) - Number(a.pinned) || a.title.localeCompare(b.title, undefined, {numeric:true, sensitivity:'base'}))
  }, [library.items, query, trash])
  const item = matches.find(p => p.id === selected) ?? matches[0]
  const saved = edit?.id ? library.items.find(p => p.id === edit.id) : undefined

  useEffect(() => {
    list.current?.querySelector('[aria-current]')?.scrollIntoView({block:'nearest'})
  }, [item?.id, item?.pinned, query, listOpen])

  function choose(id: string) {
    setError('')
    select(id)
    setListOpen(false)
  }

  function move(direction: number) {
    if (!item) return
    const next = matches[matches.indexOf(item) + direction]
    if (next) select(next.id)
  }

  function browse(deleted: boolean) {
    setError('')
    setTrash(deleted)
    setQuery('')
    setListOpen(true)
  }

  function modify(request: PromptChange) {
    act(async () => {
      const updated = await change(request)
      if (request.kind === 'delete') setDeleting(undefined)
      if (request.kind === 'restore') {
        browse(false)
        choose(request.id)
      } else if (request.kind === 'trash' || request.kind === 'delete') {
        select(undefined)
        browse(trash && updated.items.some(p => p.trashed))
      }
    })
  }

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.defaultPrevented || document.querySelector('dialog[open]')) return
      if (event.key.toLowerCase() === 'n') {
        event.preventDefault()
        setEdit(blankPrompt)
      } else if (event.key.toLowerCase() === 'f' && search.current) {
        event.preventDefault()
        setListOpen(true)
        window.requestAnimationFrame(() => search.current?.select())
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  return <main className="workspace prompts" data-view={listOpen || !item ? 'list' : 'reader'}>
    {!hasItems && !trash ? <FirstPrompt create={setEdit} trash={hasTrash ? () => browse(true) : undefined}/> : <>
      <aside className="library-sidebar" aria-label="Prompt library">
        <div className="row between library-head">
          {trash ? <button className="link" onClick={() => browse(false)}><ArrowLeft size={15}/> Your prompts</button> : <>
            <h2>Your prompts</h2>
            <button className="button compact library-add" onClick={() => setEdit(blankPrompt)}><Plus size={15}/> New</button>
          </>}
        </div>
        {trash && <h2 className="trash-title">Trash</h2>}
        <label className="library-search">
          <Search size={17} aria-hidden="true"/>
          <span className="sr">Find a prompt</span>
          <input type="search" ref={search} placeholder={trash ? 'Search Trash' : 'Find a prompt'} value={query}
            onChange={event => setQuery(event.target.value)} onKeyDown={event => {
              if (event.nativeEvent.isComposing) return
              if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                event.preventDefault()
                move(event.key === 'ArrowDown' ? 1 : -1)
              }
              if (event.key === 'Enter' && item) {
                choose(item.id)
                window.requestAnimationFrame(() => document.querySelector<HTMLButtonElement>('.prompt-copy, .prompt-restore')?.focus())
              }
              if (event.key === 'Escape') setQuery('')
            }}/>
        </label>
        <div className="library-list" ref={list}>
          {!item && <p className="muted library-list-message" role="status">No prompts found.</p>}
          {matches.map(prompt => <button key={prompt.id} className="library-item" aria-current={prompt === item || undefined} onClick={() => choose(prompt.id)}>
            <span className="library-item-title"><strong>{prompt.title}</strong>
              {prompt.pinned && !trash && <small><Pin size={13} aria-hidden="true"/><span className="sr">Pinned</span></small>}
            </span>
            <small>{prompt.text.trimStart().slice(0,180)}</small>
          </button>)}
        </div>
        {hasTrash && !trash && <button className="prompt-trash" onClick={() => browse(true)}><Trash2 size={15}/> Trash</button>}
      </aside>
      {item ? <section className="editor-pane prompt-document" aria-label="Prompt">
        <button className="back prompt-back" onClick={() => setListOpen(true)}><ChevronLeft size={16}/>{trash ? 'Trash' : 'Your prompts'}</button>
        {error && !deleting && <Alert>{error}</Alert>}
        <Reader key={item.id} item={item} version={library.version} apps={apps ?? []} modify={modify}
          edit={setEdit} remove={() => setDeleting(item)} busy={busy}/>
      </section> : <section className="boot grow prompt-no-results">
        <button className="link" onClick={() => setQuery('')}>Clear search</button>
      </section>}
    </>}
    {edit && <PromptEditor initial={edit} saved={saved ?? blankPrompt} recovered={edit === initial.draft} change={change}
      done={id => {
        setEdit(null)
        if (id) { browse(false); choose(id) }
      }}/>}
    {deleting && <Dialog title="Delete permanently?" error={error} close={() => { if (!busy) { setDeleting(undefined); setError('') } }}
      actions={<>
        <button className="button" data-focus disabled={busy} onClick={() => { setDeleting(undefined); setError('') }}>Cancel</button>
        <button className="button danger" disabled={busy} onClick={() => modify({kind:'delete',id:deleting.id})}>Delete permanently</button>
      </>}>
      <p>“{deleting.title}” will be removed from this computer. This can’t be undone.</p>
    </Dialog>}
  </main>
}

function FirstPrompt({create, trash}: {create: (edit: PromptEdit) => void, trash?: () => void}) {
  return <section className="first-prompt">
    <svg width="76" height="68" viewBox="0 0 76 68" fill="none" aria-hidden="true">
      <rect x="6" y="12" width="48" height="47" rx="7" transform="rotate(-10 6 12)" fill="var(--wash)" stroke="#b1cbb9"/>
      <rect x="20" y="14" width="49" height="46" rx="7" fill="white" stroke="#9abcaa"/>
      <path d="M31 34v-3c0-4 2-6 6-7v2c-2 1-3 2-3 3h3v5zm10 0v-3c0-4 2-6 6-7v2c-2 1-3 2-3 3h3v5z" fill="var(--leaf)"/>
      <path d="M31 41h27M31 48h20" stroke="#c0d7c7" strokeWidth="2" strokeLinecap="round"/>
    </svg>
    <h1>Save a prompt for later</h1>
    <p>Keep prompts in SOPs without adding them to your agents’ skills. Copy one or open it in a chat when you need it.</p>
    <button className="button primary" onClick={() => create(blankPrompt)}><Plus size={16}/> New prompt</button>
    <button className="link" onClick={() => create(shortsExample)}><Clapperboard size={15}/> Try a YouTube Shorts prompt</button>
    {trash && <button className="prompt-trash" onClick={trash}><Trash2 size={15}/> Trash</button>}
  </section>
}

const appNames: Record<PromptApp, string> = {t3Code:'T3 Code', claudeCode:'Claude Code', claude:'Claude', chatGpt:'ChatGPT'}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    const previous = document.activeElement
    const input = document.createElement('textarea')
    input.className = 'sr'
    input.value = text
    document.body.append(input)
    try {
      input.select()
      return document.execCommand('copy')
    } catch {
      return false
    } finally {
      input.remove()
      if (previous instanceof HTMLElement) previous.focus()
    }
  }
}

type ReaderProps = {
  item: PromptItem
  version: string
  apps: PromptApp[]
  edit: (item: PromptEdit) => void
  modify: (request: PromptChange) => void
  remove: () => void
  busy: boolean
}

function Reader({item, version, apps, edit, modify, remove, busy}: ReaderProps) {
  const {info} = useDesk()
  const {act, error, setError} = useAction()
  const [details, setDetails] = useState<string>()
  const [copied, setCopied] = useState(false)
  const [manualCopy, setManualCopy] = useState(false)
  const {id, title, text, pinned, trashed} = item
  const body = details?.trim() ? text + '\n\n' + details : text

  useEffect(() => {
    setCopied(false)
    setError('')
  }, [body, setError])

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 1800)
    return () => window.clearTimeout(timer)
  }, [copied])

  return <>
    <header className="doc-head">
      <div className="doc-title">
        <h1>{title}</h1>
        <p className="muted">{trashed ? 'In Trash' : 'Only in SOPs on this ' + info.platform}</p>
      </div>
      <div className="doc-buttons">
        {trashed ? <>
          <button className="button quiet danger" onClick={remove} disabled={busy}>Delete permanently…</button>
          <button className="button prompt-restore" disabled={busy} onClick={() => modify({kind:'restore',id})}>Restore</button>
        </> : <>
          <button className="button quiet" onClick={() => edit({id,title,text})}>Edit</button>
          <Menu chevron={false} label={<><Ellipsis size={17}/><span className="sr">Prompt options</span></>}>
            <button disabled={busy} onClick={() => modify({kind:'pin', id, pinned:!pinned})}>
              {pinned ? <PinOff size={15}/> : <Pin size={15}/>}{pinned ? 'Unpin' : 'Pin to top'}</button>
            <button onClick={() => edit({id:null,title:Array.from('Copy of ' + title).slice(0,120).join(''),text})}><Copy size={15}/>Duplicate</button>
            <hr/>
            <button className="danger" disabled={busy} onClick={() => modify({kind:'trash',id})}><Trash2 size={15}/>Move to Trash</button>
          </Menu>
          {!!apps.length && <Menu label="Open in" className="prompt-open">
            <p className="hint">Opens a draft for you to send</p>
            {apps.map(target => <button key={target} onClick={() => act(() => call('openPrompt', {target, id, version, details:details ?? ''}))}>
              {appNames[target]}<ArrowUpRight size={15} className="end"/>
            </button>)}
          </Menu>}
          <button className="button primary prompt-copy" aria-live="polite" onClick={() => act(async () => {
            if (await copyText(body)) setCopied(true)
            else setManualCopy(true)
          })}>{copied ? <><Check size={15}/> Copied</> : <><Copy size={15}/> Copy prompt</>}</button>
        </>}
      </div>
    </header>
    {error && <Alert>{error}</Alert>}
    <div className="prompt-scroll" tabIndex={0} role="region" aria-label="Prompt text">
      <article className="prompt-paper">
        <div className="prompt-body" dir="auto">{text}</div>
        {!trashed && (details === undefined ?
          <button className="link add-details" onClick={() => setDetails('')}><Plus size={15}/> Add details for this use</button> :
          <div className="prompt-details">
            <div className="row between">
              <label htmlFor="one-time-details"><strong>For this use only</strong></label>
              <button className="icon-button" aria-label="Remove details" onClick={() => setDetails(undefined)}><X size={15}/></button>
            </div>
            <textarea id="one-time-details" autoFocus value={details} rows={4} dir="auto" placeholder="Add a link, a transcript or a request…"
              onChange={event => setDetails(event.target.value)}/>
            <p className="hint">Included when you copy or open this prompt. Cleared when you leave it.</p>
          </div>)}
      </article>
    </div>
    {manualCopy && <Dialog title="Copy prompt" close={() => setManualCopy(false)}
      actions={<button className="button" onClick={() => setManualCopy(false)}>Done</button>}>
      <p>Clipboard access is unavailable. Press {info.system === 'macos' ? '⌘C' : 'Ctrl+C'} to copy the selected text.</p>
      <textarea aria-label="Full prompt" readOnly data-focus rows={9} value={body} onFocus={event => event.target.select()}/>
    </Dialog>}
  </>
}
