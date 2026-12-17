import test from 'node:test'
import assert from 'node:assert/strict'
import { createController } from '../core.js'

const guide = (id, trigger = 'first', extra = {}) => ({
  id,
  trigger,
  steps: [{ kind: 'banner', body: 'Hello' }],
  ...extra,
})
function fixture() {
  const data = new Map()
  const storage = { getItem: (k) => data.get(k), setItem: (k, v) => data.set(k, v) }
  const view = {
    available: () => true,
    show() {},
    clear() {},
    refresh() {
      return true
    },
  }
  return (guides, options = {}) =>
    createController({ storage, product: 'a', user: 'b', version: '1', guides, ...options }, view)
}

test('first use is isolated by product and user, not release', async () => {
  const make = fixture(),
    guides = [guide('a')]
  const kit = make(guides)
  assert.ok(kit.start())
  await Promise.resolve()
  kit.destroy()
  assert.equal(make(guides, { version: '2' }).start(), false)
  assert.ok(make(guides, { user: 'other' }).start())
  assert.ok(make(guides, { product: 'other' }).start())
  const again = make(guides)
  assert.ok(again.replay('a'))
  again.dismiss()
  assert.equal(again.current(), null)
})

test('per-version and per-revision history', () => {
  for (const trigger of ['version', 'revision']) {
    const make = fixture(),
      defs = (revision) => [guide('a', trigger, { revision })]
    const kit = make(defs('a'))
    kit.start()
    kit.complete()
    assert.equal(make(defs('a')).start(), false)
    assert.equal(make(defs('a'), { version: '2' }).start(), trigger === 'version')
    assert.ok(make(defs('b')).start())
  }
})

test('event and condition triggers, priority, exclusivity and snooze', () => {
  let time = 100
  const make = fixture()
  const kit = make(
    [
      guide('automatic', 'condition', { when: { ready: true } }),
      guide('priority', 'event', { priority: 10, event: 'load', when: { ready: true } }),
    ],
    { now: () => time },
  )
  assert.equal(kit.start(), false)
  assert.equal(kit.emit('load'), false)
  assert.ok(kit.emit('load', { ready: true }))
  assert.equal(kit.current().id, 'priority')
  assert.equal(kit.update(), false)
  kit.snooze(60)
  kit.update()
  assert.equal(kit.current().id, 'automatic')
  kit.dismiss()
  assert.equal(kit.emit('load'), false)
  time += 60
  assert.ok(kit.emit('load'))
  kit.update({ ready: false })
  assert.equal(kit.current(), null)
  assert.equal(kit.replay('priority'), false)
})

test('ignore blank and malformed content, fail closed for unknown facts', () => {
  const kit = fixture()([
    null,
    guide('a', 'first', { steps: [] }),
    guide('b', 'first', { steps: [{ kind: 'modal', body: ' ' }] }),
    guide('c', 'first', { when: { ready: false } }),
    guide('d', 'condition'),
    guide('e', 'first', { steps: [{ kind: 'script', body: 'bad' }] }),
  ])
  assert.equal(kit.start(), false)
  assert.ok(kit.update({ ready: false }))
  assert.equal(kit.current().id, 'c')
  kit.destroy()
  assert.equal(kit.replay('c'), false)
})

test('storage denied and provisional mount cleanup', async () => {
  const make = fixture()
  const defs = [guide('a')]
  const first = make(defs)
  first.start()
  first.destroy()
  await Promise.resolve()
  assert.ok(make(defs).start())
  const fail = () => {
    throw new Error('denied')
  }
  const kit = make(defs, { storage: { getItem: fail, setItem: fail } })
  kit.start()
  kit.dismiss()
  assert.equal(kit.start(), false)
  assert.equal(kit.update(), false)
})

test('upgrade is strictly newer with explicit baseline and actual content', () => {
  const defs = [guide('release', 'upgrade')]
  for (const [previousVersion, version, match] of [
    [undefined, '2.0', false],
    ['2.0', '1.5', false],
    ['2.0.0', '2.0', false],
    ['2.0', '2.0.1', true],
    ['1.9', '1.10', true],
    ['1.0', '4.0', true],
    ['1.0', '2.0-beta', false],
  ])
    assert.equal(fixture()(defs, { previousVersion, version }).start(), match)
  assert.equal(
    fixture()([guide('empty', 'upgrade', { steps: [] })], {
      version: '2.0',
      previousVersion: '1.0',
    }).start(),
    false,
  )
})

test('launch budget, independent replay and bounded event priority', async () => {
  const events = Array.from({ length: 10 }, (_, priority) =>
    guide('e' + priority, 'event', { priority, event: 'signal' }),
  )
  const kit = fixture()([
    guide('welcome', 'first', { priority: 15 }),
    guide('news', 'version'),
    guide('r', 'revision', { revision: 'a' }),
    ...events,
  ])
  kit.start()
  assert.equal(kit.current().id, 'welcome')
  kit.emit('signal')
  kit.emit('signal')
  kit.dismiss()
  for (let n = 9; n >= 2; n--) {
    await Promise.resolve()
    assert.equal(kit.current().id, 'e' + n)
    kit.complete()
  }
  await Promise.resolve()
  assert.equal(kit.refresh(), false)
  assert.equal(kit.update(), false)
  assert.equal(kit.current(), null)
  assert.ok(kit.replay('news'))
})

test('newer completion wins over an expired local snooze', () => {
  const make = fixture(),
    defs = [guide('a')],
    opts = { autoBudget: 3, now: () => time }
  let time = 10
  const a = make(defs, opts),
    b = make(defs, opts)
  a.start()
  a.snooze(1)
  b.replay('a')
  b.complete()
  time += 2
  assert.equal(a.update(), false)
})

test('requested reminder can resume after budget, unless another tab completed it', () => {
  const make = fixture(),
    guides = [guide('tip')]
  let time = 50
  const a = make(guides, { now: () => time })
  a.start()
  a.snooze(30)
  assert.equal(a.refresh(), false)
  time += 30
  assert.equal(a.refresh(), true)
  a.dismiss()
  assert.equal(a.refresh(), false)
})

test('queued events recheck facts when the active guide finishes', async () => {
  const kit = fixture()([guide('a'), guide('b', 'event', { event: 'show', when: { ready: true } })])
  kit.start({ ready: true })
  kit.emit('show')
  kit.update({ ready: false })
  kit.dismiss()
  await Promise.resolve()
  assert.equal(kit.current(), null)
})
