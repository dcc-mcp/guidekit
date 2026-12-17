import { createGuideKit, createController, createDOMView, type Options } from '../index.js'
const options: Options = {
  product: 'editor',
  user: 'local',
  version: '1.0',
  guides: [{ id: 'demo', trigger: 'first', steps: [{ kind: 'modal', title: 'Hello' }] }],
  resolveAnchor: (id) => document.getElementById(id),
  onAction: (id, detail) => console.log(id, detail.guideId),
}
const kit = createGuideKit(options)
kit.start({ ready: true })
kit.emit('verified')
kit.destroy()
createController(options, createDOMView(options)).destroy()

const localized = createGuideKit({
  ...options,
  locale: 'en-GB',
  dir: 'auto',
  translate: (key, params, tag) => (tag === 'en' && key === 'hi' ? String(params.name) : null),
  messages: { en: { 'guidekit.back': 'Previous' } },
  guides: [
    {
      id: 'hello',
      trigger: 'first',
      steps: [{ kind: 'banner', title: { key: 'hi', params: { name: 'Alex' }, defaultText: 'Hello' } }],
    },
  ],
})
localized.setLocale('zh-TW', { fallbackLocale: 'en' })
localized.t({ key: 'test' })
localized.back()
localized.destroy()
