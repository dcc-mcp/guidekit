import { createRequire } from 'node:module'
import { readFileSync, writeFileSync, existsSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { join, dirname, resolve } from 'node:path'
import { cpus } from 'node:os'
import assert from 'node:assert/strict'
const temp = dirname(fileURLToPath(import.meta.url)),
  require = createRequire(import.meta.url)
const { JSDOM } = require('jsdom'),
  n = Number(process.env.N || 600),
  warm = 120,
  block = 30
const out = {
  node: process.version,
  jsdom: require('jsdom/package.json').version,
  cpu: cpus()[0].model,
  clock: 'hrtime.bigint',
  n,
  warm,
  block,
  unit: 'us/op',
  sources: {},
  results: {},
  profile: {},
}
const versions = []
for (const file of process.argv.length > 2 ? process.argv.slice(2) : ['.']) {
  const dir = resolve(temp, file)
  const hashes = Object.fromEntries(
    ['index.js', 'core.js', 'dom.js', 'i18n.js', 'guidekit.css']
      .filter((f) => existsSync(join(dir, f)))
      .map((f) => [
        f,
        createHash('sha256')
          .update(readFileSync(join(dir, f)))
          .digest('hex'),
      ]),
  )
  out.sources[file] = hashes
  versions.push({ label: file, dir, ...(await import(pathToFileURL(join(dir, 'index.js')))) })
}
const langs = ['zh-CN', 'en-US', 'ja-JP']
const messages = {
  'zh-Hans': { title: '连接 {app}', badge: '入门', body: '选择软件，检查连接。', open: '打开设置' },
  en: {
    title: 'Connect {app}',
    badge: 'Start',
    body: 'Choose a host and check the connection.',
    open: 'Open settings',
  },
  ja: {
    title: '{app} に接続',
    badge: '入門',
    body: 'ソフトウェアを選び、接続を確認します。',
    open: '設定を開く',
    'guidekit.done': '完了',
    'guidekit.later': '後で',
    'guidekit.close': '閉じる',
  },
}
const t = process.hrtime.bigint
function fixture(v, kind, mode) {
  const { window: w } = new JSDOM('<main></main><button id="anchor">Host</button>', {
    url: 'https://local.invalid/',
    pretendToBeVisual: true,
  })
  const doc = w.document,
    root = doc.querySelector('main'),
    a = doc.querySelector('button')
  const style = doc.createElement('style')
  style.textContent = readFileSync(join(v.dir, 'guidekit.css'), 'utf8')
  doc.head.append(style)
  a.getBoundingClientRect = () => ({
    top: 40,
    bottom: 72,
    left: 100,
    right: 200,
    width: 100,
    height: 32,
  })
  const msg = (k) =>
    mode.startsWith('literal')
      ? messages.en[k].replace('{app}', 'Blender')
      : { key: k, params: { app: 'Blender' } }
  const step = {
    kind,
    anchor: 'target',
    badge: msg('badge'),
    title: msg('title'),
    body: msg('body'),
    actions: [{ id: 'open', label: msg('open') }],
  }
  const duplicate = mode.startsWith('literal-version')
  const opts = {
    root,
    product: 'dcc-buddy',
    user: 'local',
    version: '1.2.0',
    guides: [{ id: 'connect', trigger: duplicate ? 'version' : 'manual', steps: [step] }],
    messages,
    resolveAnchor: () => a,
  }
  let mounts = 0
  opts.onChange = (s) => {
    if (s) mounts++
  }
  const make = (locale) => v.createGuideKit({ ...opts, locale })
  let kit = make('ja-JP')
  if (duplicate) {
    assert.ok(kit.start())
    kit.dismiss()
  } else assert.ok(kit.replay('connect'))
  const panel = root.querySelector('.gk-panel')
  const ops = {
    switch: (l) => kit.setLocale(l),
    same: () => kit.setLocale('ja-JP'),
    remount: (l) => {
      kit.destroy()
      kit = make(l)
      kit.replay('connect')
    },
    'literal-replay': () => kit.replay('connect'),
    'literal-version-update': () => kit.update(),
    'literal-version-start': () => {
      kit.destroy()
      kit = make('ja-JP')
      kit.start()
    },
  }
  function verify(i) {
    if (duplicate) {
      assert.equal(mounts, 1)
      assert.equal(kit.current(), null)
      return
    }
    assert.equal(kit.current().id, 'connect')
    if (!mode.startsWith('literal')) {
      const j = mode === 'same' ? 2 : i % 3
      assert.equal(root.querySelector('.gk-layer').lang, langs[j])
      assert.equal(root.querySelector('.gk-message').textContent, Object.values(messages)[j].body)
      if (mode !== 'remount') {
        assert.equal(mounts, 1)
        assert.equal(root.querySelector('.gk-panel'), panel)
      }
    }
  }
  return {
    w,
    run: ops[mode],
    verify,
    close() {
      kit.destroy()
      w.close()
    },
  }
}
async function bench(group) {
  const tasks = group.map(([v, kind, mode]) => ({
    name: [v.label, kind, mode].join('/'),
    ...fixture(v, kind, mode),
    samples: [],
  }))
  for (let begin = -warm; begin < n; begin += block) {
    for (const task of tasks) {
      for (let i = begin; i < Math.min(begin + block, n); i++) {
        const locale = langs[(i + warm) % 3],
          start = t()
        task.run(locale)
        const us = Number(t() - start) / 1000
        if (i >= 0) task.samples.push(us)
        await Promise.resolve()
        if (i % block >= block - 3 || i === -1) task.verify(i + warm)
      }
    }
    tasks.push(tasks.shift())
  }
  for (const task of tasks) {
    task.close()
    const a = task.samples.sort((a, b) => a - b)
    const row = { p50: a[Math.ceil(0.5 * n) - 1], p95: a[Math.ceil(0.95 * n) - 1] }
    out.results[task.name] = row
    console.log(task.name, row)
  }
}
const loc = versions.filter((v) => out.sources[v.label]['i18n.js'])
for (const kind of ['banner', 'popover'])
  await bench(loc.flatMap((v) => ['switch', 'remount', 'same'].map((mode) => [v, kind, mode])))
await bench(
  versions.flatMap((v) =>
    ['literal-replay', 'literal-version-update', 'literal-version-start'].map((mode) => [
      v,
      'banner',
      mode,
    ]),
  ),
)
for (const v of loc) {
  const task = fixture(v, 'popover', 'switch')
  let calls = 0,
    reads = 0,
    elapsed = 0
  const orig = task.w.getComputedStyle,
    Original = Intl.Locale
  task.w.getComputedStyle = function (...args) {
    const now = t()
    const val = orig.apply(this, args)
    elapsed += Number(t() - now)
    reads++
    return val
  }
  Intl.Locale = new Proxy(Original, {
    construct(target, args) {
      calls++
      return Reflect.construct(target, args)
    },
  })
  let sum = 0
  for (let i = 0; i < 150; i++) {
    const start = t()
    task.run(langs[i % 3])
    sum += Number(t() - start)
    await Promise.resolve()
  }
  Intl.Locale = Original
  task.close()
  out.profile[v.label] = {
    samples: 150,
    localeConstructs: calls,
    styleReads: reads,
    styleShare: elapsed / sum,
  }
  console.log('profile', v.label, out.profile[v.label])
}
if (process.env.REPORT)
  writeFileSync(resolve(process.env.REPORT), JSON.stringify(out, null, 2), { flag: 'wx' })
