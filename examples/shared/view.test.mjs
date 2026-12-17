import test from 'node:test'
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { existsSync, readFileSync } from 'node:fs'
import { createView } from './view.mjs'
import { launch } from './server.mjs'

const sdk = new URL('../../sdk/', import.meta.url)
const { JSDOM } = createRequire(new URL('package.json', sdk))('jsdom')
const { createGuideKit } = await import(
  new URL(existsSync(new URL('index.js', sdk)) ? 'index.js' : 'dist/index.js', sdk)
)

for (const id of ['static-client', 'wecom']) {
  test('in-memory page + SDK + live local runtime: ' + id, async (t) => {
    const app = await launch(id)
    t.after(() => app.close())
    const { window: w } = new JSDOM(readFileSync(new URL('./index.html', import.meta.url), 'utf8'), {
      url: app.origin,
    })
    t.after(() => w.close())
    const doc = w.document
    let state
    const request = async (intent) => {
      const result = await fetch(
        app.origin + '/runtime',
        intent
          ? {
              method: 'POST',
              headers: { Origin: app.origin, 'Content-Type': 'application/json', 'X-GuideKit': '1' },
              body: JSON.stringify(intent),
            }
          : {},
      )
      assert.ok(result.ok)
      state = await result.json()
      return state
    }
    const view = createView(doc, createGuideKit, request)
    t.after(() => view.destroy())
    view.present(await request())
    let acknowledged = false
    for (let i = 0; i < 18 && state.status !== 'completed'; i++) {
      const primary = doc.querySelector('button.primary')
      assert.ok(primary)
      if (state.step.kind === 'private') {
        assert.equal(doc.querySelector('.gk-layer,input,textarea,iframe,[contenteditable]'), null)
        assert.equal(primary.dataset.intent, 'ack')
        acknowledged = true
      } else if (state.status === 'active') {
        assert.equal(doc.querySelector('.gk-message').textContent, state.step.instruction.defaultText)
        assert.equal(view.resolveAnchor(state.step.anchor), primary)
      }
      await primary.onclick()
    }
    assert.equal(acknowledged, id === 'wecom')
    assert.equal(state.status, 'completed')
    assert.equal(doc.querySelector('progress').value, state.total)
    await doc.querySelector('[data-intent=replay]').onclick()
    assert.equal(state.binding.checkpoint, 0)
    state.label = null
    view.present(state)
    assert.equal(doc.querySelector('[data-intent=use]'), null)
    assert.ok(doc.getElementById('notice').textContent)
  })
}
