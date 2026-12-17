import { JSDOM } from 'jsdom'
import test from 'node:test'
import assert from 'node:assert/strict'
import { createGuideKit } from '../index.js'
import { position } from '../dom.js'

function fixture(t) {
  const { window: w } = new JSDOM(
    '<button id="open">open</button><div id="anchor" aria-describedby="old"></div>',
    { pretendToBeVisual: true, url: 'https://local.invalid' },
  )
  t.after(() => w.close())
  w.HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  w.HTMLDialogElement.prototype.close = function () {
    this.open = false
  }
  const doc = w.document
  const get = (selector) => doc.querySelector(selector)
  const anchor = get('#anchor')
  anchor.getBoundingClientRect = () => ({
    left: 10,
    right: 60,
    top: 50,
    bottom: 100,
    width: 50,
    height: 50,
  })
  const actions = []
  const make = (steps, opts = {}) =>
    createGuideKit({
      root: doc.body,
      product: 'test',
      user: 'a',
      version: 'v1',
      resolveAnchor: (id) => doc.getElementById(id),
      onAction: (...args) => actions.push(args),
      guides: [{ id: 'a', trigger: 'manual', steps }],
      ...opts,
    })
  return { get, make, anchor, actions, w, doc }
}

test('modal Escape restores focus, text stays inert, cleanup removes old handlers', (t) => {
  const { make, get, doc, w, actions } = fixture(t)
  const kit = make([{ kind: 'modal', title: '<img onerror=bad>', actions: [{ id: 'ok', label: 'OK' }] }])
  get('#open').focus()
  kit.replay('a')
  assert.equal(doc.activeElement, get('dialog'))
  assert.equal(get('img'), null)
  const old = get('.gk-button')
  old.click()
  assert.equal(actions[0][0], 'ok')
  get('dialog').dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
  assert.equal(doc.activeElement, get('#open'))
  assert.equal(get('.gk-layer'), null)
  old.click()
  assert.equal(actions.length, 1)
})

test('host events gate task tours, pending anchor resolves after render', (t) => {
  const { get, make, anchor, doc } = fixture(t)
  const kit = make([
    { kind: 'spotlight', anchor: 'anchor', body: 'Task', advanceOn: 'verified' },
    { kind: 'tooltip', anchor: 'next', body: 'Done' },
  ])
  assert.ok(kit.replay('a'))
  assert.ok(get('.gk-ring'))
  assert.equal(get('.gk-primary'), null)
  assert.equal(kit.next(), false)
  assert.equal(kit.emit('unrelated'), false)
  assert.equal(kit.emit('verified'), false)
  const next = doc.createElement('button')
  next.id = 'next'
  next.getBoundingClientRect = anchor.getBoundingClientRect
  doc.body.append(next)
  kit.refresh()
  assert.equal(kit.current().index, 1)
  assert.equal(anchor.getAttribute('aria-describedby'), 'old')
  next.remove()
  assert.equal(kit.refresh(), false)
  assert.equal(get('.gk-layer'), null)
  assert.equal(kit.current(), null)
  doc.body.append(next)
  assert.ok(kit.refresh())
  assert.equal(kit.current().index, 1)
  kit.destroy()
  assert.equal(next.hasAttribute('aria-describedby'), false)
  assert.equal(get('.gk-layer'), null)
})

test('all remaining families mount, dispatch only host actions and clean up', (t) => {
  const { get, make, actions, anchor } = fixture(t)
  for (const kind of ['hotspot', 'inline', 'banner', 'toast', 'checklist', 'sidebar', 'survey']) {
    const kit = make([
      {
        kind,
        anchor: 'anchor',
        body: 'Guide',
        options: ['好', '一般'],
        items: [{ id: 'resource', label: 'Open' }],
      },
    ])
    assert.ok(kit.replay('a'))
    assert.equal(get('.gk-layer').dataset.kind, kind)
    if (kind === 'inline') assert.ok(anchor.contains(get('.gk-layer')))
    if (kind === 'hotspot') {
      assert.ok(get('.gk-panel').hidden)
      get('.gk-dot').click()
      assert.equal(get('.gk-panel').hidden, false)
    }
    if (kind === 'survey') {
      get('.gk-button').click()
      assert.equal(actions.at(-1)[1].value, '好')
    }
    get('.gk-item').click()
    assert.equal(actions.at(-1)[0], 'resource')
    get('.gk-primary').click()
    assert.equal(get('.gk-layer'), null)
    kit.destroy()
  }
})

test('position flips at viewport edge and clamps to padding', () => {
  const p = position({ left: 380, right: 400, top: 260, bottom: 280 }, 200, 100, 400, 300)
  assert.ok(p.left >= 12 && p.left <= 188)
  assert.ok(p.top >= 12 && p.top + 100 <= 260)
})

test('trusted portal cleans up before replacement and ignores declarative functions', (t) => {
  const { make, get, anchor, doc } = fixture(t)
  let disposed = 0
  const kit = make(
    [
      {
        kind: 'popover',
        title: 'Panel',
        anchor: 'anchor',
        mountContent() {
          assert.fail()
        },
      },
      { kind: 'tooltip', body: 'Tip', anchor: 'anchor' },
    ],
    {
      hostControls: true,
      mountContent(container, snapshot, api) {
        assert.ok(container.isConnected)
        const el = doc.createElement('button')
        el.textContent = snapshot.id
        el.onclick = api.next
        container.append(el)
        return () => {
          assert.ok(container.isConnected)
          disposed++
        }
      },
    },
  )
  assert.ok(kit.replay('a'))
  assert.equal(get('.gk-close'), null)
  assert.equal(doc.activeElement, get('.gk-panel'))
  assert.equal(get('.gk-arrow').dataset.edge, 'top')
  anchor.getBoundingClientRect = () => ({
    left: 20,
    right: 60,
    width: 40,
    top: 728,
    bottom: 760,
    height: 32,
  })
  Object.defineProperty(get('.gk-panel'), 'scrollHeight', { value: 280 })
  kit.refresh()
  assert.equal(get('.gk-arrow').dataset.edge, 'bottom')
  get('.gk-content button').click()
  assert.equal(disposed, 1)
  kit.destroy()
  kit.destroy()
  assert.equal(disposed, 2)
})

test('narrow windows cap panel height, badge is text and outside pointer dismisses', (t) => {
  const { make, get, w } = fixture(t)
  const kit = make([{ kind: 'tooltip', badge: '<new>', anchor: 'anchor' }])
  assert.ok(kit.replay('a'))
  assert.equal(get('.gk-badge').textContent, '<new>')
  const p = position({ left: 270, right: 308, top: 175, bottom: 210 }, 296, 420, 320, 360)
  assert.deepEqual(p, { left: 12, top: 12, maxHeight: 151, flip: true, arrow: 277 })
  get('#open').dispatchEvent(new w.Event('pointerdown', { bubbles: true }))
  assert.equal(kit.current(), null)
})

test('missing target releases dialog and permits cancellation while waiting', (t) => {
  const { make, get } = fixture(t)
  const kit = make([
    { kind: 'modal', title: 'welcome' },
    { kind: 'tooltip', body: 'tip', anchor: 'later' },
  ])
  kit.replay('a')
  assert.equal(kit.next(), false)
  assert.equal(get('dialog'), null)
  assert.equal(kit.current(), null)
  assert.equal(kit.dismiss(), true)
  assert.equal(kit.refresh(), false)
})

test('synchronous completion in a second mount cannot resurrect the step', (t) => {
  const { make, get } = fixture(t)
  let mounted = 0,
    disposed = 0
  const kit = make(
    [
      { kind: 'banner', title: 'one' },
      { kind: 'modal', title: 'two' },
    ],
    {
      mountContent(container, snapshot, api) {
        mounted++
        if (snapshot.index === 1) api.complete()
        return () => disposed++
      },
    },
  )
  kit.replay('a')
  kit.next()
  kit.refresh()
  assert.equal(kit.current(), null)
  assert.equal(get('.gk-layer'), null)
  assert.equal(mounted, 2)
  assert.equal(disposed, 2)
})
