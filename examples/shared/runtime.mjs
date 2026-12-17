import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
export { session } from './session.mjs'

// Only one line can be outstanding. No inherited credentials, logs or external commands.
export function processRuntime(executable) {
  const child = spawn(executable, ['runtime'], {
    windowsHide: true,
    stdio: ['pipe', 'pipe', 'ignore'],
    env: process.platform === 'win32' ? { SystemRoot: process.env.SystemRoot } : {},
  })
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  let ended = false
  child.on('error', () => {
    ended = true
  })
  child.stdin.on('error', () => {
    ended = true
  })
  return {
    async send(command) {
      if (ended) throw Error('runtime_closed')
      child.stdin.write(JSON.stringify(command) + '\n')
      const line = await lines.next()
      if (line.done) throw Error('runtime_closed')
      const result = JSON.parse(line.value)
      if (!result.ok) throw Error(result.error)
      return result.state
    },
    close() {
      child.stdin.end()
    },
  }
}
