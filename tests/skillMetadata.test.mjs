import test from 'node:test'
import assert from 'node:assert/strict'
import { purposeField, replacePurpose } from '../src/skillMetadata.ts'

test('Only the description changes alongside nested fields, flags and comments', () => {
  const original = '\uFEFF---\r\nname: scene\r\ndescription: "Draw: a scene" # keep\r\nlicense: MIT\r\nmetadata:\r\n  version: "0.3.0"\r\n  description: internal\r\nuser-invocable: true\r\n---\r\n# Scene'
  assert.equal(purposeField(original).value, 'Draw: a scene')
  const next = 'New "scene"\n# or: sketch'
  const edited = replacePurpose(original, next)
  assert.equal(edited, original.replace('"Draw: a scene"', JSON.stringify(next)))
  assert.equal(purposeField(edited).value, next)
  assert.equal(edited.slice(purposeField(edited).prefix.length), '# Scene')
})

test('Folded descriptions preserve the following property and document separator', () => {
  const original = '---\ndescription: >-\n  first\n  second\nother: [a, b]\n---\n\nBody\n'
  assert.equal(purposeField(original).value, 'first second')
  assert.equal(replacePurpose(original,'replacement'), '---\ndescription: "replacement"\nother: [a, b]\n---\n\nBody\n')
})

test('Ambiguous metadata stays intact in the full editor', () => {
  for (const value of ['description: a\ndescription: b', 'description: [a,b]', 'metadata:\n  description: nested', 'description: "unfinished']) {
    const text = '---\n' + value + '\n---\n# Scene'
    assert.equal(purposeField(text), null)
    assert.equal(replacePurpose(text, 'replacement'), text)
  }
})
