import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { AlertCircle, Check, ChevronDown, ChevronsUpDown, X } from 'lucide-react'
import { problem } from '../api'
import mark from '../../docs/brand/sops.svg'
import type { DependencyList } from 'react'

export function Mark({ large = false }: {large?: boolean}) {
  return <img className={large ? 'mark large' : 'mark'} alt="" src={mark} />
}

export function Alert({children}: {children: ReactNode}) {
  return <div className="alert" role="alert"><AlertCircle size={17} /><div>{children}</div></div>
}

export function Success({children}: {children: ReactNode}) {
  return <div className="success" role="status"><Check size={17} /><div>{children}</div></div>
}

export function Select({label, value, onChange, children, disabled}: {
  label: string, value: string, onChange: (value: string) => void, children: ReactNode, disabled?: boolean
}) {
  return <label className="select">
    <select value={value} aria-label={label} onChange={e => onChange(e.target.value)} disabled={disabled}>{children}</select>
    <ChevronsUpDown size={15} />
  </label>
}

export function Menu({label, children, align = 'right', className = '', chevron = true}: {
  label: ReactNode, children: ReactNode, align?: 'left'|'right', className?: string, chevron?: boolean
}) {
  const [open, setOpen] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  const wrap = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const dismiss = (e: Event) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false)
    }
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      e.stopPropagation()
      setOpen(false)
      button.current?.focus()
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('focusin', dismiss)
    document.addEventListener('keydown', escape, true)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('focusin', dismiss)
      document.removeEventListener('keydown', escape, true)
    }
  }, [open])
  return <div className="menu" ref={wrap}>
    <button ref={button} className={'button quiet ' + className} aria-expanded={open} onClick={() => setOpen(v => !v)}>
      {label}{chevron && <ChevronDown size={14} />}
    </button>
    {open && <div className={'popover ' + align} onClick={e => {
      if ((e.target as Element).closest('button')) setOpen(false)
    }}>{children}</div>}
  </div>
}

export function Dialog({title, children, close, wide = false, intro, actions, error}: {
  title: string, children: ReactNode, close: () => void, wide?: boolean, intro?: ReactNode, actions?: ReactNode, error?: string
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const id = useId()
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    const first = dialog.querySelector<HTMLElement>('[data-focus]')
    first?.focus()
    return () => dialog.close()
  }, [])
  return <dialog ref={ref} aria-labelledby={id} className={wide ? 'wide' : ''}
    onCancel={e => {e.preventDefault(); close()}}>
    <div className="dialog-head">
      <h2 id={id}>{title}</h2>
      <button type="button" aria-label="Close" className="icon-button" onClick={close}><X size={18}/></button>
    </div>
    {intro && <div className="dialog-intro">{intro}</div>}
    <div className="dialog-content stack">{children}</div>
    {error && <div className="dialog-error"><Alert>{error}</Alert></div>}
    {actions && <div className="dialog-actions">{actions}</div>}
  </dialog>
}

export function useLoad<T>(load: () => Promise<T>, deps: DependencyList) {
  const [data,setData] = useState<T>()
  const [error,setError] = useState('')
  const [serial,setSerial] = useState(0)
  const [busy,setBusy] = useState(true)
  const refresh = () => setSerial(v => v+1)
  useEffect(() => {
    let active = true
    setBusy(true)
    setError('')
    load().then(value => { if (active) setData(value) })
      .catch(err => { if (active) setError(problem(err)) })
      .finally(() => {if (active) setBusy(false)})
    return () => { active = false }
  }, [...deps,serial])
  return {data, error, busy, refresh, setData, setError}
}

export function useAction() {
  const [busy,setBusy] = useState(false)
  const [error,setError] = useState('')
  const pending = useRef(false)
  function act(work: () => Promise<unknown>) {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    setError('')
    work().catch(e => setError(problem(e))).finally(() => {pending.current = false; setBusy(false)})
  }
  return {busy, error, act, setError}
}
