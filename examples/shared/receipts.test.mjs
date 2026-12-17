import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { processRuntime, session } from './runtime.mjs'
import { fileURLToPath } from 'node:url'
import { createHost } from '../wecom/host.mjs'

test('manual boundary has no adapter calls; wrong subscription receipt fails until a new request', async (t) => {
  const bin = new URL(
    '../../target/debug/' + (process.platform === 'win32' ? 'guidekit.exe' : 'guidekit'),
    import.meta.url,
  )
  const rt = processRuntime(fileURLToPath(bin))
  t.after(() => rt.close())
  const guide = JSON.parse(readFileSync(new URL('../wecom/course.json', import.meta.url), 'utf8'))
  const receipts = []
  const host = createHost((binding, configured) => {
    assert.equal(configured, true)
    receipts.push(binding.correlation_id)
    if (receipts.length === 1) binding.correlation_id = 0
    return { binding, ok: true }
  })
  const dispatch = await session(rt, guide, host)
  let state = await dispatch()
  async function act(action) {
    state = await dispatch({ action, binding: state.binding })
  }
  for (const actId of ['use', 'enter', 'use', 'use']) await act(actId)
  assert.equal(state.step.kind, 'private')
  const external = host.resolve(state.binding.surface)
  let observations = 0
  for (const [owner, key] of [
    [host, 'summary'],
    [external, 'observe'],
    [external, 'activate'],
    [external, 'resolveAnchor'],
  ]) {
    const original = owner[key].bind(owner)
    owner[key] = (...args) => {
      observations++
      return original(...args)
    }
  }
  await dispatch()
  await assert.rejects(act('use'))
  assert.equal(observations, 0)
  for (const actId of ['ack', 'use', 'use', 'enter']) await act(actId)
  assert.equal(state.step.kind, 'verify')
  assert.deepEqual(receipts, [])
  await act('use')
  assert.equal(state.status, 'failed')
  await act('retry')
  await act('use')
  assert.equal(state.status, 'completed')
  assert.notEqual(receipts[0], receipts[1])
})
