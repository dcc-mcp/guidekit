import { SurfaceAdapter, register } from '../shared/adapter.mjs'

export function createHost() {
  // This is the actual in-memory preference of this standalone practice app.
  let workspace = false,
    enabled = false
  const resolve = register(
    new SurfaceAdapter('client', {
      workspace: {
        kind: 'fact',
        label: '打开工作台',
        activate() {
          workspace = true
        },
        read: () => workspace,
      },
      settings: { kind: 'handoff', target: 'settings', label: '进入设置' },
      verify: {
        kind: 'verify',
        label: '验证自动保存',
        verify: (binding) => ({ binding, ok: workspace && enabled }),
      },
    }),
    new SurfaceAdapter('settings', {
      autosave: {
        kind: 'fact',
        label: '启用自动保存',
        activate() {
          enabled = true
        },
        read: () => enabled,
      },
      back: { kind: 'return', target: 'client', label: '返回 DCC Buddy' },
    }),
  )
  return {
    resolve,
    title: '开启自动保存',
    subtitle: '在独立练习区调整偏好，再回到工作台验证。',
    surfaces: { client: 'DCC Buddy', settings: '偏好设置' },
    summary: () => [
      workspace ? '工作台已打开' : '工作台未打开',
      enabled ? '自动保存已开启' : '自动保存未开启',
    ],
    restoreFacts(facts) {
      workspace = facts.includes('desk')
      enabled = facts.includes('enabled')
    },
    reset() {
      workspace = enabled = false
    },
  }
}
