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
