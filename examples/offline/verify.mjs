import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { readFileSync, existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { Script } from 'node:vm'
import { wasmRuntime } from '../../adapters/wasm/runtime.mjs'

const here = fileURLToPath(new URL('.', import.meta.url))
const root = resolve(here, '../..')
const { JSDOM, ResourceLoader } = createRequire(join(root, 'sdk/package.json'))('jsdom')
const bytes = readFileSync(
  join(root, 'adapters/wasm/target/wasm32-unknown-unknown/release/guidekit_wasm.wasm'),
)
const guide = JSON.parse(readFileSync(join(root, 'examples/static-client/course.json'), 'utf8'))
const binary = process.platform === 'win32' ? 'guidekit.exe' : 'guidekit'
const native = [
  join(root, 'adapters/wasm/target/native/debug', binary),
  join(root, 'target/debug', binary),
].find((file) => existsSync(file))

test('one binding and command sequence gives identical Rust JSONL and browser snapshots', async (t) => {
  assert.ok(native, 'Build the native GuideKit reference before testing')
  let count = 0,
    state,
    now = 1700000000000,
    send
  async function fresh() {
    const wasm = await wasmRuntime(bytes)
    const child = spawn(native, ['runtime'], {
      windowsHide: true,
      stdio: ['pipe', 'pipe', 'ignore'],
      env: process.platform === 'win32' ? { SystemRoot: process.env.SystemRoot } : {},
    })
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
    const exit = new Promise((resolve, reject) => {
      child.once('error', reject)
      child.once('exit', resolve)
    })
    t.after(async () => {
      child.stdin.end()
      wasm.close()
      assert.equal(await exit, 0)
    })
    send = async (command, error) => {
      const actual = wasm.handle(command)
      child.stdin.write(JSON.stringify(command) + '\n')
      const line = await lines.next()
      assert.equal(line.done, false)
      assert.deepEqual(actual, JSON.parse(line.value))
      count++
      if (error) assert.equal(actual.error, error)
      else assert.equal(actual.ok, true, JSON.stringify(actual))
      if (actual.state) state = actual.state
      return actual
    }
  }
  const event = (kind, payload = {}, error, binding = state.binding) =>
    send({ op: 'event', now, event: { binding, input: { kind, ...payload } } }, error)
  await fresh()
  await send({ op: 'start', guide, session_id: 'offline-test', now })
  const first = state.binding
  await event('fact', { name: 'desk', value: false }, 'condition_false')
  await event('fact', { name: 'desk', value: true })
  await event('session.pause', {}, 'stale_or_unbound', first)
  await event('handoff.start', { target: 'settings' })
  now = state.binding.expires_at - 1
  await send({ op: 'state', now })
  assert.equal(state.status, 'waiting')
  const stale = state.binding
  now++
  await send({ op: 'state', now })
  assert.equal(state.status, 'expired')
  await event('surface.enter', {}, 'stale_or_unbound', stale)
  await event('session.retry')
  await event('handoff.start', { target: 'settings' })
  await event('surface.enter')
  await event('fact', { name: 'enabled', value: true })
  await event('handoff.return', { target: 'client' })
  await event('surface.enter')
  await event('verification.success', {}, 'invalid_transition')
  await event('verification.request')
  await event('verification.failure')
  assert.equal(state.status, 'failed')
  const { journal } = await send({ op: 'save' })
  const before = state
  await fresh()
  await send({ op: 'restore', journal, now })
  assert.deepEqual(state, before)
  await event('session.retry')
  await event('verification.request')
  await event('verification.success')
  assert.equal(state.status, 'completed')
  await event('session.replay')
  await event('fact', { name: 'desk', value: true }, 'stale_or_unbound', first)
  t.diagnostic(count + ' JSONL/WASM responses matched')
})

function sandbox(t, id) {
  const denied = []
  const html = readFileSync(join(here, 'dist', id + '.html'), 'utf8')
  let now = 1700000000000,
    dom
  class NoResources extends ResourceLoader {
    fetch(url) {
      denied.push(url)
      throw Error('no_resources')
    }
  }
  async function load(saved) {
    dom?.window.close()
    dom = new JSDOM(html, {
      url: 'file:///practice.html',
      runScripts: 'outside-only',
      resources: new NoResources(),
      pretendToBeVisual: true,
    })
    const win = dom.window
    const block = () => {
      denied.push('network')
      throw Error('network_disabled')
    }
    Object.assign(win, {
      TextEncoder,
      TextDecoder,
      structuredClone,
      MessageChannel,
      fetch: block,
      XMLHttpRequest: block,
      Worker: block,
      SharedWorker: block,
      WebSocket: block,
      EventSource: block,
      open: block,
    })
    win.navigator.sendBeacon = block
    win.Date.now = () => now
    if (saved) win.history.replaceState(structuredClone(saved), '')
    const doc = win.document
    assert.equal(doc.querySelectorAll('script').length, 1)
    assert.equal(doc.querySelector('script[src],link[href],iframe,img,object,embed'), null)
    const content = doc.querySelector('script').textContent
    const csp = doc.querySelector('meta[http-equiv="Content-Security-Policy"]').content
    assert.ok(csp.includes("connect-src 'none'"))
    assert.ok(csp.includes('sha256-' + createHash('sha256').update(content).digest('base64')))
    assert.equal(typeof win.process, 'undefined')
    assert.equal(typeof win.require, 'undefined')
    new Script(content, { filename: 'offline.js' }).runInContext(dom.getInternalVMContext())
    const limit = performance.now() + 10000
    while (
      !doc.querySelector('[data-intent]') &&
      !doc.querySelector('#notice').textContent &&
      performance.now() < limit
    ) {
      await new Promise((done) => setTimeout(done, 10))
    }
    assert.ok(doc.querySelector('[data-intent]'), doc.querySelector('#notice').textContent)
  }
  t.after(() => {
    dom?.window.close()
    assert.deepEqual(denied, [])
  })
  const get = (s) => dom.window.document.querySelector(s)
  return {
    load,
    get,
    saved: () => JSON.stringify(dom.window.history.state),
    reload: () => load(dom.window.history.state),
    advance(ms) {
      now += ms
    },
    async click(action) {
      const control = get('[data-intent="' + action + '"]')
      assert.ok(control, 'Missing ' + action + ' at ' + get('#stage').textContent)
      assert.equal(control.disabled, false)
      await control.onclick()
    },
  }
}

test('standalone file without a network, including reload, expiry, failed verification and retry', async (t) => {
  const app = sandbox(t, 'static-client')
  await app.load()
  assert.ok(app.get('#guide .gk-message'))
  await app.click('pause')
  await app.reload()
  await app.click('resume')
  await app.click('use')
  await app.click('use')
  app.advance(300000)
  await app.reload()
  await app.click('retry')
  await app.click('use')
  await app.click('enter')
  await app.click('use')
  await app.reload()
  await app.click('use')
  await app.click('enter')
  await app.click('test-failure')
  await app.reload()
  await app.click('retry')
  await app.click('use')
  assert.equal(app.get('progress').position, 1)
  await app.reload()
  await app.click('replay')
  assert.equal(app.get('progress').value, 0)
  await app.click('cancel')
  assert.ok(app.get('[data-intent="replay"]'))
})

test('offline simulated channel uses only a local MessageChannel and isolates private steps', async (t) => {
  const app = sandbox(t, 'wecom')
  await app.load()
  let privateSeen = false
  for (let i = 0; i < 20; i++) {
    const primary = app.get('button.primary')
    assert.ok(primary)
    const action = primary.dataset.intent
    if (action === 'replay') break
    if (action === 'ack') {
      privateSeen = true
      assert.equal(app.get('.gk-layer,input,textarea,iframe,[contenteditable]'), null)
      await app.reload()
      assert.equal(app.get('.gk-layer,input,textarea,iframe,[contenteditable]'), null)
    }
    if (app.get('[data-intent="test-failure"]')) {
      await app.click('test-failure')
      await app.click('retry')
      await app.reload()
    }
    await app.click(action)
  }
  assert.ok(privateSeen)
  assert.equal(app.get('progress').position, 1)
})
test('rollback at checkpoint 3 protects the original bookmark and absolute expiry', async (t) => {
  const app = sandbox(t, 'static-client')
  await app.load()
  for (const action of ['use', 'use', 'enter', 'use']) await app.click(action)
  assert.equal(app.get('progress').value, 3)
  const original = app.saved()
  app.advance(-1)
  await app.reload()
  assert.equal(app.saved(), original)
  assert.ok(app.get('[data-intent="restore"]'))
  app.advance(1)
  await app.click('restore')
  assert.equal(app.get('progress').value, 3)
  app.advance(300000)
  await app.reload()
  assert.ok(app.get('[data-intent="retry"]'))
  const expired = app.saved()
  app.advance(-300001)
  await app.reload()
  assert.equal(app.saved(), expired)
  app.advance(300001)
  await app.click('restore')
  assert.ok(app.get('[data-intent="retry"]'))
})
test('reloading a saved verification offers retry and requires a fresh explicit click', async (t) => {
  const app = sandbox(t, 'static-client')
  await app.load()
  for (const action of ['use', 'use', 'enter', 'use', 'use', 'enter']) await app.click(action)
  const journal = JSON.parse(app.saved()).guidekit
  const rt = await wasmRuntime(bytes)
  t.after(() => rt.close())
  const ready = await rt.send({ op: 'restore', journal, now: journal.now })
  await rt.send({
    op: 'event',
    now: journal.now,
    event: { binding: ready.binding, input: { kind: 'verification.request' } },
  })
  await app.load({ guidekit: await rt.send({ op: 'save' }) })
  assert.ok(app.get('[data-intent=cancel]'))
  await app.click('retry')
  assert.ok(app.get('progress').position < 1)
  await app.click('use')
  assert.equal(app.get('progress').position, 1)
})

test('bad bookmark stays intact until explicit discard', async (t) => {
  const app = sandbox(t, 'static-client')
  const invalid = { guidekit: { guide, now: 1700000000000, entries: [] } }
  await app.load(invalid)
  assert.deepEqual(JSON.parse(app.saved()), invalid)
  await app.click('restore')
  assert.deepEqual(JSON.parse(app.saved()), invalid)
  await app.click('discard')
  assert.equal(app.get('progress').value, 0)
  assert.ok(JSON.parse(app.saved()).guidekit.session_id)
})
