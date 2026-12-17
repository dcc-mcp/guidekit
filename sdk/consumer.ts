// A standalone consumer. The only application dependency is the installed runtime pack.
import {
  createRuntime,
  createSession,
  register,
  SurfaceAdapter,
  type Course,
  type Intent,
} from '@dcc-mcp/guidekit/runtime'
import { processRuntime } from '@dcc-mcp/guidekit/runtime/node'
import { createGuideKit } from '@dcc-mcp/guidekit'

function check(value: unknown): asserts value {
  if (!value) throw Error('consumer assertion failed')
}
async function rejects(fn: () => unknown) {
  try {
    await fn()
  } catch {
    return
  }
  throw Error('unsupported capability accepted')
}

const guide: Course = {
  id: 'publisher',
  version: 1,
  steps: [
    {
      id: 'open',
      surface: 'editor',
      anchor: 'options',
      kind: 'handoff',
      target: 'preferences',
      instruction: 'Open preferences',
    },
    {
      id: 'enabled',
      surface: 'preferences',
      anchor: 'stamp',
      kind: 'fact',
      instruction: 'Enable a stamp',
    },
    {
      id: 'return',
      surface: 'preferences',
      anchor: 'return',
      kind: 'return',
      target: 'editor',
      instruction: 'Return to editor',
    },
    {
      id: 'proof',
      surface: 'editor',
      anchor: 'check',
      kind: 'verify',
      instruction: { key: 'preview.check', defaultText: 'Check preview' },
    },
  ],
}
let stamp = false
let preview = ''
let checks = 0
const editor = new SurfaceAdapter('editor', {
  options: { kind: 'handoff', label: 'Preferences', target: 'preferences' },
  check: {
    kind: 'verify',
    label: 'Check preview',
    verify(binding) {
      checks++
      return { binding, ok: stamp && preview === 'stamped' }
    },
  },
})
const preferences = new SurfaceAdapter('preferences', {
  stamp: {
    kind: 'fact',
    label: 'Add stamp',
    activate() {
      stamp = true
    },
    read: () => stamp,
  },
  return: { kind: 'return', label: 'Back', target: 'editor' },
})
const resolve = register(editor, preferences)
check(typeof processRuntime === 'function' && typeof createGuideKit === 'function')
await rejects(() => resolve('unknown'))
await rejects(() => register(editor, editor))
await rejects(() => editor.activate(guide.steps[0]))
await rejects(
  () => new SurfaceAdapter('bad', { unsupported: { kind: 'verify', label: 'Incomplete' } as never }),
)
const engine = await createRuntime()
try {
  const dispatch = await createSession(engine, guide, resolve)
  const press = async (action: Intent['action']) =>
    dispatch({ action, binding: (await dispatch()).binding })
  await rejects(() => press('test-failure' as never))
  await rejects(() => press('verification.success' as never))
  const initial = await dispatch()
  for (const action of ['use', 'enter', 'use', 'use', 'enter'] as const) await press(action)
  check((await dispatch()).status === 'active' && checks === 0)
  check((await press('use')).status === 'failed')
  await press('retry')
  preview = 'stamped'
  check((await press('use')).status === 'completed' && Number(checks) === 2)
  await rejects(() => dispatch({ binding: initial.binding, action: 'use' }))
  console.log(
    'Standalone TypeScript host: two registered surfaces, negative check, retry and verified completion',
  )
} finally {
  engine.close()
}
