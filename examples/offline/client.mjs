import { wasmRuntime } from '../../adapters/wasm/runtime.mjs'
import { session } from '../shared/session.mjs'
import { createView } from '../shared/view.mjs'

function sameCourse(a, b) {
  if (a === b) return true
  if (
    !a ||
    !b ||
    typeof a !== 'object' ||
    typeof b !== 'object' ||
    Array.isArray(a) !== Array.isArray(b)
  )
    return false
  const keys = Object.keys(b)
  return (
    keys.length === Object.keys(a).length &&
    keys.every((k) => Object.hasOwn(a, k) && sameCourse(a[k], b[k]))
  )
}

// Do not run host actions from a saved journal. Only restore the mock boolean model.
async function openPractice(runtime, course, host, saved) {
  const transport = {
    async send(command) {
      if (command.op === 'start' && saved !== undefined) {
        if (!sameCourse(saved?.guide, course)) throw Error('invalid_bookmark')
        // Restore against the actual clock. Never shift an existing deadline to make it fit.
        const state = await runtime.send({ op: 'restore', journal: saved, now: command.now })
        host.restoreFacts(state.facts)
        return state
      }
      try {
        return await runtime.send(command)
      } finally {
        // Save the request before awaiting the provider, including expiry on rejected events.
        const result = runtime.handle({ op: 'save' })
        if (result.ok) {
          try {
            history.replaceState({ ...history.state, guidekit: result.journal }, '')
          } catch {
            document.querySelector('footer').textContent =
              '离线练习 · 无法更新存档，刷新后可能丢失进度。'
          }
        }
      }
    },
  }
  return session(transport, course, host)
}

export async function start({ createGuideKit, createHost, course, base64 }) {
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
  const stage = document.getElementById('stage')
  const notice = document.getElementById('notice')
  async function open(discard = false) {
    const runtime = await wasmRuntime(bytes)
    const saved = discard ? undefined : history.state?.guidekit
    let request
    try {
      request = await openPractice(runtime, course, createHost(), saved)
      const initial = await request()
      const view = createView(document, createGuideKit, request)
      notice.textContent = ''
      view.present(initial)
      window.addEventListener('pagehide', (event) => {
        if (!event.persisted) {
          view.destroy()
          runtime.close()
        }
      })
    } catch (error) {
      runtime.close()
      if (saved === undefined) throw error
      document.getElementById('title').textContent = '练习存档已保留'
      document.getElementById('progress').textContent = '等待恢复'
      document.querySelector('progress').removeAttribute('value')
      notice.textContent =
        error.message === 'invalid_time'
          ? '系统时间早于存档。请校准时钟，再尝试恢复。原请求不会延期。'
          : '无法验证原存档。请确认课程版本，或明确放弃此存档再重新练习。'
      stage.replaceChildren()
      for (const [id, title] of [
        ['restore', '重新尝试恢复'],
        ['discard', '放弃存档并重新练习'],
      ]) {
        const button = document.createElement('button')
        button.type = 'button'
        button.dataset.intent = id
        button.textContent = title
        button.onclick = async () => {
          for (const b of stage.querySelectorAll('button')) b.disabled = true
          await open(id === 'discard')
        }
        stage.append(button)
      }
    }
  }
  await open()
}
