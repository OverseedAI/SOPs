import { createContext, useContext, useEffect, type RefObject } from 'react'
import type { Action, Setup, Skill, Summary } from './api'
import type { useDraft } from './useDraft'
import type { usePrivateSync } from './usePrivateSync'
import type { EditorHandle } from './editor/MarkdownEditor'

export type Panel =
  | { type: 'review', action: Action, receipt?: string, copiesFor?:string, skill?:Skill }
  | { type: 'switchSkill', skill: Skill }
  | { type: 'agents' | 'computers' | 'history' | 'diagnostics' | 'search' | 'capture' | 'move' | 'conflict' | 'audience' | 'githubSkill' | 'newSkill' | 'skillSettings' | 'manageDrafts' }
  | { type: 'cloud', publish?: boolean }
  | { type: 'publish', id: string }

export type Page = 'instructions' | 'skills' | 'prompts' | 'preview'
export type Flow = { type: 'welcome' | 'cloudJoin' | 'invite' | 'join' | 'import' | 'folders' } | { type: 'incoming', id: string } | { type: 'cloudIncoming', version: number }

export type ShellActions = {
  reopen: () => void
  refreshDraft: () => Promise<void>
  info: Summary
  update: (info: Summary) => void
  reload: () => Promise<Summary>
  flow: (next?: Flow) => void
  notify: (message: string) => void
  report: (message: string) => void
}

export type Desk = ShellActions & {
  sync: ReturnType<typeof usePrivateSync>
  setup: Setup
  page: Page
  pageTo: (page:Page) => void
  openPrompt: (id: string) => void
  panel?: Panel
  show: (panel?: Panel) => void
  source: (id: string, line?: number) => Promise<void>
  editor: RefObject<EditorHandle | null>
  focusRequest: RefObject<{id:string, line?:number} | null>
  draft: ReturnType<typeof useDraft>
  agent: string
  host: string
  target: (agent:string, host:string) => void
  changes: number
  revision: number
  review: (action?: Action, copiesFor?:string, skill?: Skill) => void
  task: (fn: () => Promise<unknown>) => void
}

export const DeskContext = createContext<Desk | null>(null)
export function useDesk() {
  const desk = useContext(DeskContext)
  if (!desk) throw new Error('Open this screen from the editor.')
  return desk
}

export function useEditorFocus(id?: string) {
  const { editor, focusRequest } = useDesk()
  useEffect(() => {
    const request = focusRequest.current
    if (!request || request.id !== id || !editor.current) return
    focusRequest.current = null
    if (request.line) editor.current.reveal(request.line)
    else editor.current.focus()
  })
}
