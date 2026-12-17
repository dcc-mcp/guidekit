import { test } from 'node:test'
import assert from 'node:assert/strict'
import { launch } from './server.mjs'

export async function exercise(id, steps) {
  const app = await launch(id)
  const url = app.origin + '/runtime'
  const get = async () => (await fetch(url)).json()
  const send = (binding, action, extra = {}) =>
    fetch(url, {
      method: 'POST',
      headers: { origin: app.origin, 'Content-Type': 'application/json', 'X-GuideKit': '1' },
      body: JSON.stringify({ binding, action, ...extra }),
    })
  try {
    assert.equal((await fetch(app.origin + '/')).status, 200)
    assert.equal((await fetch(app.origin + '/sdk/index.js')).status, 200)
    assert.equal((await fetch(app.origin + '/Cargo.toml')).status, 404)
    assert.equal((await fetch(url, { method: 'POST' })).status, 403)
    assert.equal((await fetch(url, { headers: { origin: 'https://example.invalid' } })).status, 403)
    let state = await get()
    const first = state.binding
    async function act(action) {
      const response = await send(state.binding, action)
      assert.equal(response.status, 200, action)
      state = await response.json()
    }
    await act('pause')
    assert.equal(state.status, 'paused')
    await act('resume')
    assert.equal((await send(first, 'use')).status, 409)
    for (const [expected, action] of steps) {
      assert.equal(state.step.id, expected)
      assert.notEqual(state.status, 'completed')
      if (state.step.kind === 'private') {
        assert.equal(state.label, null)
        assert.deepEqual(state.summary, [])
        assert.equal((await send(state.binding, 'use')).status, 409)
        const rejection = await send(state.binding, 'ack', { unexpected: 'discard-me' })
        assert.equal(rejection.status, 409)
        assert.ok(!(await rejection.text()).includes('discard-me'))
      }
      await act(action)
      assert.deepEqual((await get()).binding, state.binding)
    }
    assert.equal(state.step.kind, 'verify')
    assert.equal(state.status, 'active')
    assert.equal((await send(state.binding, 'verification.success')).status, 409)
    await act('test-failure')
    assert.equal(state.status, 'failed')
    await act('retry')
    const old = state.binding
    const pair = await Promise.all([send(old, 'use'), send(old, 'use')])
    assert.deepEqual(pair.map((r) => r.status).sort(), [200, 409])
    state = await get()
    assert.equal(state.status, 'completed')
    await act('replay')
    assert.equal(state.binding.checkpoint, 0)
    assert.equal((await send(first, 'use')).status, 409)
    assert.deepEqual(state.facts, [])
    await act('cancel')
    assert.equal(state.status, 'cancelled')
  } finally {
    await app.close()
  }
}
test('static client, actual loopback transport and Rust process', () =>
  exercise('static-client', [
    ['desk', 'use'],
    ['preferences', 'use'],
    ['preferences', 'enter'],
    ['enabled', 'use'],
    ['back', 'use'],
    ['back', 'enter'],
  ]))
test('mock external handoff, private boundary and subscription', () =>
  exercise('wecom', [
    ['open', 'use'],
    ['open', 'enter'],
    ['workspace', 'use'],
    ['assistant', 'use'],
    ['manual', 'ack'],
    ['configured', 'use'],
    ['return', 'use'],
    ['return', 'enter'],
  ]))
