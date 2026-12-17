import { JSDOM } from 'jsdom'
import test from 'node:test'
import assert from 'node:assert/strict'
import { createGuideKit } from '../index.js'

function fixture(t) {
  const { window: w } = new JSDOM('<main></main>', { url: 'https://test.invalid' })
  t.after(() => w.close())
  const root = w.document.querySelector('main')
  const get = (sel) => root.querySelector(sel)
  const make = (steps, extra = {}) =>
    createGuideKit({
      product: 'app',
      user: 'u',
      version: '1',
      root,
      guides: [{ id: 'welcome', trigger: 'first', steps }],
      ...extra,
    })
  return { make, get, w }
}

test('legacy literals, built-in buttons, accessible progress, back and host overrides', (t) => {
  const { make, get } = fixture(t)
  const kit = make([
    { kind: 'banner', body: 'Original {name}' },
    { kind: 'checklist', title: 'Tasks', items: [{ id: 'open', label: 'Open', done: true }] },
  ])
  kit.start()
  assert.equal(get('.gk-message').textContent, 'Original {name}')
  assert.equal(get('.gk-primary').textContent, '下一步')
  kit.setLocale('en-us')
  assert.equal(get('.gk-layer').lang, 'en-US')
  assert.equal(get('.gk-close').getAttribute('aria-label'), 'Close')
  assert.equal(get('.gk-count').getAttribute('aria-label'), 'Step 1 of 2')
  assert.equal(get('.gk-primary').textContent, 'Next')
  kit.next()
  assert.equal(get('.gk-item').getAttribute('aria-label'), 'Completed: Open')
  assert.equal(get('.gk-primary').textContent, 'Done')
  assert.equal(get('.gk-back').textContent, 'Back')
  kit.setLocale('zh-TW')
  assert.equal(get('.gk-close').getAttribute('aria-label'), '關閉')
  assert.equal(get('.gk-button').textContent, '稍後')
  get('.gk-back').click()
  assert.equal(kit.current().index, 0)
  kit.setLocale('fr', {
    messages: { fr: { 'guidekit.step': 'Étape {current} sur {total}', 'guidekit.next': 'Suivant' } },
  })
  assert.equal(get('.gk-count').getAttribute('aria-label'), 'Étape 1 sur 2')
  assert.equal(get('.gk-primary').textContent, 'Suivant')
})

test('Chinese script-safe fallback and BCP 47 canonicalization', (t) => {
  const { make } = fixture(t)
  const kit = make([], {
    messages: { zh: { word: '简' }, 'zh-hant': { word: '繁' }, en: { word: 'English' } },
  })
  for (const tag of ['zh-TW', 'zh-HK', 'zh-MO', 'zh-Hant', 'zh-Hant-CN', 'zh-TW-u-nu-hanidec']) {
    kit.setLocale(tag)
    assert.equal(kit.t({ key: 'word' }), '繁', tag)
  }
  for (const tag of ['zh', 'zh-CN', 'zh-SG', 'zh-Hans-TW']) {
    kit.setLocale(tag)
    assert.equal(kit.t({ key: 'word' }), '简', tag)
  }
  kit.setLocale('zh-TW', {
    messages: { zh: { word: '简' }, 'zh-Hans': { word: '简' } },
    fallbackLocale: 'zh-CN',
  })
  assert.equal(kit.t({ key: 'word', defaultText: 'default' }), 'default')
  assert.equal(kit.label('close'), '關閉')
  kit.setLocale('invalid_locale', { fallbackLocale: 'en-GB' })
  assert.equal(kit.locale, 'en-GB')
})

test('host translator, catalog, fallback, missing keys and params are plain text', (t) => {
  const { make, get } = fixture(t)
  const kit = make(
    [
      {
        kind: 'banner',
        title: { key: 'title', params: { n: 0 } },
        body: { key: 'body', params: { name: '<img src=x>' } },
        actions: [
          {
            id: 'a',
            label: { key: 'missing', params: { disabled: false }, defaultText: 'Disabled {disabled}' },
          },
        ],
      },
    ],
    {
      locale: 'de-AT',
      translate: (key, p, locale) => {
        if (key === 'title' && locale === 'de') return 'Anzahl ' + p.n
        if (key === 'missing') throw Error('no message')
        return key
      },
      messages: { en: { body: 'Hello {name}' }, de: { body: 'Hallo {name}', cancel: 'Beenden' } },
      labels: { close: { key: 'cancel', defaultText: 'Stop' } },
    },
  )
  kit.start()
  assert.equal(get('.gk-title').textContent, 'Anzahl 0')
  assert.equal(get('.gk-close').getAttribute('aria-label'), 'Beenden')
  assert.equal(get('.gk-message').textContent, 'Hallo <img src=x>')
  assert.equal(get('img'), null)
  assert.equal(get('.gk-button').textContent, 'Disabled false')
  assert.equal(kit.t({ key: 'unknown' }), '')
  kit.setLocale('it')
  assert.equal(get('.gk-message').textContent, 'Hello <img src=x>')
  assert.equal(get('.gk-close').getAttribute('aria-label'), 'Stop')
})

test('locale changes keep form, focus, step, exposure history and action identity', async (t) => {
  const { make, get, w } = fixture(t)
  const steps = [
    { kind: 'banner', title: 'Start' },
    {
      kind: 'inline',
      anchor: 'slot',
      body: { key: 'note', defaultText: 'Note' },
      actions: [{ id: 'save', label: { key: 'save', defaultText: 'Save' } }],
    },
  ]
  const slot = w.document.createElement('section')
  w.document.body.append(slot)
  // The fixture queries descendants of main.
  w.document.querySelector('main').append(slot)
  let mounts = 0,
    changes = 0,
    last
  const kit = make(steps, {
    locale: 'en',
    resolveAnchor: () => slot,
    onChange() {
      changes++
    },
    onAction(id) {
      last = id
    },
    mountContent(el, active) {
      if (active.index === 1) {
        mounts++
        el.append(w.document.createElement('input'))
      }
    },
  })
  kit.start()
  kit.next()
  await Promise.resolve()
  const input = get('input')
  input.value = 'unsaved'
  input.focus()
  const history = JSON.stringify(w.localStorage)
  kit.setLocale('ar-EG', { messages: { ar: { note: 'ملاحظة', save: 'حفظ' } } })
  assert.equal(get('.gk-layer').dir, 'rtl')
  assert.equal(get('.gk-message').textContent, 'ملاحظة')
  assert.equal(get('.gk-button').textContent, 'حفظ')
  assert.equal(w.document.activeElement, input)
  assert.equal(input.value, 'unsaved')
  assert.equal(kit.current().index, 1)
  assert.equal(mounts, 1)
  assert.equal(changes, 2)
  assert.equal(JSON.stringify(w.localStorage), history)
  get('.gk-button').click()
  assert.equal(last, 'save')
  kit.setLocale('he', { dir: 'ltr' })
  assert.equal(get('.gk-layer').dir, 'ltr')
  kit.setLocale('fa', { dir: 'auto' })
  assert.equal(get('.gk-layer').dir, 'rtl')
  kit.dismiss()
  assert.equal(make(steps, { locale: 'fr' }).start(), false)
})

test('unresolved content does not consume the launch budget', (t) => {
  const { make } = fixture(t)
  const kit = make([{ kind: 'banner', body: { key: 'empty' } }], { locale: 'en' })
  assert.equal(kit.start(), false)
  kit.setLocale('en', { messages: { en: { empty: 'Ready' } } })
  assert.equal(kit.refresh(), true)
})

test('same locale is inert until an explicit reload, including a mutated catalog', (t) => {
  const { make, get, w } = fixture(t)
  const el = w.document.createElement('button')
  w.document.body.append(el)
  let top = 40,
    calls = 0,
    reads = 0
  el.getBoundingClientRect = () => {
    reads++
    return { left: 60, right: 160, width: 100, top, bottom: top + 30, height: 30 }
  }
  const messages = { en: { title: 'Before' } }
  const kit = make([{ kind: 'popover', anchor: 'a', title: { key: 'title' } }], {
    messages,
    locale: 'en-US',
    resolveAnchor: () => el,
    translate() {
      calls++
    },
  })
  kit.start()
  const old = [calls, reads]
  const node = get('.gk-panel')
  kit.setLocale('en-US')
  kit.setLocale('en-us')
  assert.deepEqual([calls, reads], old)
  messages['en-US'] = { title: 'After' }
  top = 120
  kit.setLocale('en-US', {})
  assert.equal(get('.gk-title').textContent, 'After')
  assert.equal(node.style.top, '162px')
  top = 160
  kit.setLocale('ja')
  assert.equal(node.style.top, '202px')
  assert.equal(get('.gk-title').textContent, 'Before')
  assert.equal(get('.gk-panel'), node)
  kit.setLocale('ja', { translate: (key) => (key === 'title' ? 'New translator' : undefined) })
  assert.equal(get('.gk-title').textContent, 'New translator')
  kit.destroy()
})

test('shared catalog index never shares user strings or callback output', (t) => {
  const { make } = fixture(t)
  const shared = { en: { title: 'Default' } }
  const before = make([], { locale: 'en', messages: shared, translate: () => 'Local user' })
  const after = make([], { locale: 'en', messages: shared })
  assert.equal(before.t({ key: 'title' }), 'Local user')
  assert.equal(after.t({ key: 'title' }), 'Default')
  shared.en = { title: 'Updated' }
  assert.equal(after.t({ key: 'title' }), 'Updated')
})
