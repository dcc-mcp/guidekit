import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { wasmRuntime } from '../../adapters/wasm/runtime.mjs'
import { createHost } from '../wecom/host.mjs'
import { session } from '../shared/session.mjs'

const bytes = readFileSync(
  new URL(
    '../../adapters/wasm/target/wasm32-unknown-unknown/release/guidekit_wasm.wasm',
    import.meta.url,
  ),
)
const course = JSON.parse(readFileSync(new URL('../wecom/course.json', import.meta.url), 'utf8'))
async function fixture(t, verify, timeoutMs) {
  const clock = { time: 1000 }
  const runtime = await wasmRuntime(bytes)
  t.after(() => runtime.close())
  const host = createHost((binding) => verify(binding, clock))
  const dispatch = await session(runtime, course, host, () => clock.time, { timeoutMs })
  const act = async (action) => dispatch({ action, binding: (await dispatch()).binding })
  for (const action of ['use', 'enter', 'use', 'use']) await act(action)
  assert.equal((await dispatch()).step.kind, 'private')
  const ready = async () => {
    for (const action of ['ack', 'use', 'use', 'enter']) await act(action)
    assert.equal((await dispatch()).step.kind, 'verify')
  }
  return { clock, runtime, host, dispatch, act, ready }
}

test('one millisecond rollback during a positive receipt cannot complete or strand verification', async (t) => {
  let first = true
  const f = await fixture(t, (binding, clock) => {
    if (first) {
      clock.time--
      first = false
    }
    return { binding, ok: true }
  })
  await f.ready()
  await f.act('use').catch(() => {})
  f.clock.time = 1000
  const failed = await f.dispatch()
  assert.equal(failed.status, 'failed')
  await f.act('retry')
  assert.equal((await f.act('use')).status, 'completed')
})

test('private boundary works with a detached external surface', async (t) => {
  const f = await fixture(t)
  const resolve = f.host.resolve
  let lookups = 0
  f.host.resolve = () => {
    lookups++
    throw Error('detached')
  }
  const state = await f.dispatch()
  assert.equal(lookups, 0)
  const next = await f.dispatch({ binding: state.binding, action: 'ack' })
  assert.equal(next.step.id, 'configured')
  assert.equal(next.label, null)
  f.host.resolve = resolve
  assert.ok((await f.dispatch()).label)
  f.host.resolve = () => {
    throw Error('detached')
  }
  assert.equal((await f.dispatch({ binding: next.binding, action: 'cancel' })).status, 'cancelled')
})

test('cancelling inside the private boundary never touches the detached adapter', async (t) => {
  const f = await fixture(t)
  const state = await f.dispatch()
  let lookups = 0
  f.host.resolve = () => {
    lookups++
    throw Error('detached')
  }
  assert.equal((await f.dispatch({ binding: state.binding, action: 'cancel' })).status, 'cancelled')
  assert.equal(lookups, 0)
})
test('a missing provider reply times out and rejects a late positive receipt', async (t) => {
  let resolve
  const f = await fixture(
    t,
    (binding) =>
      new Promise((done) => {
        resolve = () => done({ binding, ok: true })
      }),
    30,
  )
  await f.ready()
  const result = await f.act('use')
  assert.equal(result.status, 'failed')
  resolve()
  assert.equal((await f.dispatch()).status, 'failed')
  assert.equal((await f.act('retry')).status, 'active')
})

test('cancellation is not blocked by adapter I/O and a delayed receipt cannot complete', async (t) => {
  let entered, release
  const begun = new Promise((done) => {
    entered = done
  })
  const f = await fixture(
    t,
    (binding) =>
      new Promise((done) => {
        release = () => done({ binding, ok: true })
        entered()
      }),
  )
  await f.ready()
  const pending = f.act('use').catch((e) => e.message)
  await begun
  assert.equal((await f.dispatch()).status, 'verifying')
  assert.equal((await f.act('cancel')).status, 'cancelled')
  release()
  assert.equal(await pending, 'stale_receipt')
  assert.equal((await f.dispatch()).status, 'cancelled')
})

test('new attempt is independent of interrupted verification, even after a stale success', async (t) => {
  let release,
    entered,
    first = true
  const begun = new Promise((done) => {
    entered = done
  })
  const f = await fixture(t, (binding) => {
    if (!first) return { binding, ok: true }
    first = false
    return new Promise((done) => {
      release = () => done({ binding, ok: true })
      entered()
    })
  })
  await f.ready()
  const pending = f.act('use').catch((e) => e.message)
  await begun
  const old = (await f.dispatch()).binding
  assert.equal((await f.act('retry')).status, 'active')
  release()
  assert.equal(await pending, 'stale_receipt')
  const final = await f.act('use')
  assert.equal(final.status, 'completed')
  assert.notEqual(old.correlation_id, final.binding.correlation_id)
})

test('expiry during verification rejects a valid-looking reply even after a clock rewind', async (t) => {
  const f = await fixture(t, (binding, clock) => {
    clock.time += 300000
    return { binding, ok: true }
  })
  await f.ready()
  assert.equal((await f.act('use')).status, 'expired')
  f.clock.time = 1000
  assert.equal((await f.dispatch()).status, 'expired')
  await assert.rejects(f.act('retry'), /invalid_time/)
  assert.equal((await f.act('cancel')).status, 'cancelled')
})

test('a restored verifying bookmark is invalidated, never automatically verified', async (t) => {
  const f = await fixture(t)
  await f.ready()
  const before = await f.dispatch()
  const checking = await f.runtime.send({
    op: 'event',
    now: f.clock.time,
    event: { binding: before.binding, input: { kind: 'verification.request' } },
  })
  const journal = await f.runtime.send({ op: 'save' })
  const instance = await wasmRuntime(bytes)
  t.after(() => instance.close())
  const transport = {
    send: (c) => instance.send(c.op === 'start' ? { op: 'restore', journal, now: c.now } : c),
  }
  let calls = 0
  const dispatch = await session(
    transport,
    course,
    createHost(() => calls++),
    () => f.clock.time,
  )
  const result = await dispatch()
  assert.equal(calls, 0)
  assert.equal(result.status, 'failed')
  assert.ok(result.binding.seq > checking.binding.seq)
  await assert.rejects(
    instance.send({
      op: 'event',
      now: f.clock.time,
      event: { binding: checking.binding, input: { kind: 'verification.success' } },
    }),
    /stale_or_unbound/,
  )
  const next = await dispatch({ binding: result.binding, action: 'retry' })
  assert.equal(next.status, 'active')
})

test('interrupted provider rejects without echoing the error', async (t) => {
  const f = await fixture(t, () => {
    throw Error('discard-me')
  })
  await f.ready()
  const state = await f.act('use')
  assert.equal(state.status, 'failed')
  assert.ok(!JSON.stringify(state).includes('discard-me'))
})
