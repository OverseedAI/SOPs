import { isMap, isScalar, parseDocument } from 'yaml'

export function purposeField(text: string) {
  const start = /^(?:\uFEFF)?---[ \t]*\r?\n/.exec(text)
  if (!start) return null
  const offset = start[0].length
  const end = /^(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/m.exec(text.slice(offset))
  if (!end || !end[0].endsWith('\n')) return null
  const prefix = text.slice(0, offset + end.index + end[0].length)
  const header = text.slice(offset, offset + end.index)
  try {
    const doc = parseDocument(header, { logLevel: 'silent' })
    if (doc.errors.length || !isMap(doc.contents)) return null
    const field = doc.get('description', true)
    if (!isScalar(field) || typeof field.value !== 'string' || !field.range) return null
    const [from, to] = field.range
    const original = header.slice(from, to)
    const length = original.replace(/[\r\n]+$/, '').length
    return { value: field.value, from: offset + from, to: offset + from + length, prefix }
  } catch {
    return null
  }
}

export function replacePurpose(text: string, description: string) {
  const field = purposeField(text)
  if (!field || field.value === description) return text
  const quoted = JSON.stringify(description).replace(/[\u0085\u2028\u2029]/g, char =>
    '\\u' + char.charCodeAt(0).toString(16).padStart(4, '0'))
  return text.slice(0, field.from) + quoted + text.slice(field.to)
}
