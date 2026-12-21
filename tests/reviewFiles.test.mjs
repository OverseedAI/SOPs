import test from 'node:test'
import assert from 'node:assert/strict'
import { groupReviewFiles, libraryOnly } from '../src/reviewFiles.ts'

const library = name => ({ kind: 'source', id: 'shared/skills/' + name, before: null, after: 'example' })
const agents = [{ id: 'editor', name: 'Editor', skills: 'C:\\Example\\skills\\' }]

test('One skill keeps source files and app copies separate, with SKILL.md first', () => {
  const script = library('scene/scripts/render.js')
  const cover = library('scene/SKILL.md')
  const copy = { kind: 'skill', id: 'editor', path: 'C:\\Example\\skills\\scene\\scripts\\render.js' }
  const second = library('scene-2/SKILL.md')
  const changes = [script, copy, second, cover]
  const { bundles, other } = groupReviewFiles(changes, agents)
  assert.deepEqual(bundles.map(bundle => bundle.skill), ['scene', 'scene-2'])
  const { destinations } = bundles[0]
  assert.deepEqual(destinations.get('').files.map(file => file.change), [cover, script])
  assert.deepEqual(destinations.get('editor').files, [{ name: 'scripts/render.js', change: copy }])
  assert.deepEqual(other, [])
})

test('Instructions and unrecognized restore paths stay individually reviewable', () => {
  const changes = [
    { kind: 'source', id: 'shared/core.md' },
    { kind: 'output', id: 'editor' },
    { kind: 'skill', id: 'editor', path: 'C:/Example/skills-old/scene/SKILL.md' },
    { kind: 'skill', id: 'retired', path: '/previous/scene/SKILL.md' },
  ]
  assert.deepEqual(groupReviewFiles(changes, agents), { bundles: [], other: changes })
})

test('Save to library is limited to local skill saves with no other effects', () => {
  const file = library('scene/SKILL.md')
  const plan = { options: { action: 'apply' }, links: [], retained: [], sharedLinks: {}, autoShare: [], changes: [file] }
  assert.ok(libraryOnly(plan))
  for (const extra of [
    { changes: [] }, { changes: [file, { kind: 'output' }] }, { changes: [{...file, after: null}] },
    { changes: [file, { kind: 'skill' }] }, { changes: [file, {kind: 'source', id: 'shared/core.md'}] },
    { options: { action: 'restore' } }, { links: [{ skill: 'scene' }] },
    { retained: ['/previous/scene'] }, { sharedLinks: { scene: ['editor'] } }, { autoShare: [file.id] },
  ]) assert.equal(libraryOnly({ ...plan, ...extra }), false)
})

test('Restore distinguishes both filenames when a skill switches availability', () => {
  const entry = library('scene/SKILL.md')
  const active = {...entry, path:'/library/scene/SKILL.md'}
  const inactive = {...entry, path:'/library/scene/SKILL.md.disabled', before:entry.after, after:null}
  const { bundles } = groupReviewFiles([inactive, active], agents)
  assert.deepEqual(bundles[0].destinations.get('').files.map(file => file.name), ['SKILL.md', 'SKILL.md.disabled'])
})
