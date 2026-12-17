import { SurfaceAdapter, register } from '../shared/adapter.mjs'

// A new in-process channel per request. No external transport or stored credentials.
async function subscribe(binding, ready) {
  const { port1, port2 } = new MessageChannel()
  try {
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(Error('no_ack')), 3000)
      port2.onmessage = ({ data }) => {
        if (data.kind === 'subscribe') port2.postMessage({ binding: data.binding, ok: ready })
      }
      port1.onmessage = ({ data }) => {
        clearTimeout(timer)
        resolve(data)
      }
      port1.postMessage({ kind: 'subscribe', binding })
    })
  } finally {
    port1.close()
    port2.close()
  }
}

export function createHost(channel = subscribe) {
  let workspace = false,
    bot = false,
    configured = false
  const resolve = register(
    new SurfaceAdapter('client', {
      open: { kind: 'handoff', label: '打开模拟企业微信', target: 'workbench' },
      subscribe: {
        kind: 'verify',
        label: '验证本次通道订阅',
        verify: (binding) => channel(binding, configured),
      },
    }),
    new SurfaceAdapter('workbench', {
      workspace: {
        kind: 'fact',
        label: '进入工作台',
        activate() {
          workspace = true
        },
        read: () => workspace,
      },
      assistant: {
        kind: 'fact',
        label: '选择智能机器人',
        activate() {
          bot = workspace
        },
        read: () => bot,
      },
      // No registered control for the private step. The host only accepts a bare checkpoint.
      configured: {
        kind: 'fact',
        label: '确认模拟配置',
        activate() {
          configured = bot
        },
        read: () => configured,
      },
      return: { kind: 'return', target: 'client', label: '返回 DCC Buddy' },
    }),
  )
  return {
    title: '验证智能机器人通道',
    subtitle: '企业微信模拟练习 · 不连接真实账号，不需要任何密钥。',
    surfaces: { client: 'DCC Buddy', workbench: '企业微信 · 模拟工作台' },
    resolve,
    summary: () => [
      workspace ? '工作台已打开' : '工作台未打开',
      bot ? '已选择智能机器人' : '尚未选择机器人',
      configured ? '模拟配置已生效，仍需独立验证' : '未配置',
    ],
    restoreFacts(facts) {
      workspace = facts.includes('workspace')
      bot = facts.includes('assistant')
      configured = facts.includes('configured')
    },
    reset() {
      workspace = bot = configured = false
    },
  }
}
