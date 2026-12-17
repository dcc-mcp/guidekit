import { createServer } from 'node:http'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { join, dirname, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { processRuntime, session } from './runtime.mjs'

const shared = dirname(fileURLToPath(import.meta.url))
const root = resolve(shared, '../..')
const sdk = join(root, 'sdk')
const executable = join(
  root,
  'target',
  'debug',
  process.platform === 'win32' ? 'guidekit.exe' : 'guidekit',
)
const policy =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'"

function assets() {
  const files = new Map([
    ['/', join(shared, 'index.html')],
    ['/app.mjs', join(shared, 'app.mjs')],
    ['/style.css', join(shared, 'style.css')],
    ['/view.mjs', join(shared, 'view.mjs')],
    ['/guidekit.css', join(sdk, 'guidekit.css')],
  ])
  // One package seam for the original source release and compiled TypeScript releases.
  const build = existsSync(join(sdk, 'index.js')) ? sdk : join(sdk, 'dist')
  if (!existsSync(join(build, 'index.js'))) throw Error('Build the Web SDK first')
  for (const name of ['index', 'core', 'dom', 'i18n', 'handoff', 'types']) {
    const file = join(build, name + '.js')
    if (existsSync(file)) files.set('/sdk/' + name + '.js', file)
  }
  return files
}

export async function launch(id) {
  if (!['static-client', 'wecom'].includes(id)) throw Error('unknown_course')
  if (!existsSync(executable))
    throw Error('Build guidekit first with vx cargo build --locked --target-dir target')
  const files = assets()
  const lesson = join(root, 'examples', id)
  const guide = JSON.parse(await readFile(join(lesson, 'course.json'), 'utf8'))
  const { createHost } = await import(pathToFileURL(join(lesson, 'host.mjs')))
  const runtime = processRuntime(executable)
  let dispatch
  try {
    dispatch = await session(runtime, guide, createHost())
  } catch {
    runtime.close()
    throw Error('runtime_start_failed')
  }
  let origin
  const server = createServer({ maxHeaderSize: 8192, requestTimeout: 5000 }, async (req, res) => {
    const reply = (code, text = '', type = 'text/plain') => {
      res.writeHead(code, {
        'Content-Type': type + '; charset=utf-8',
        'Cache-Control': 'no-store',
        'Content-Security-Policy': policy,
        'X-Content-Type-Options': 'nosniff',
        'Cross-Origin-Resource-Policy': 'same-origin',
        'Referrer-Policy': 'no-referrer',
      })
      res.end(text)
    }
    try {
      if (
        'http://' + req.headers.host !== origin ||
        (req.headers.origin && req.headers.origin !== origin)
      )
        return reply(403)
      if (req.method === 'GET' && files.has(req.url)) {
        const body = await readFile(files.get(req.url))
        return reply(
          200,
          body,
          req.url === '/' ? 'text/html' : req.url.endsWith('.css') ? 'text/css' : 'text/javascript',
        )
      }
      if (req.url !== '/runtime') return reply(404)
      if (req.method === 'GET') return reply(200, JSON.stringify(await dispatch()), 'application/json')
      if (
        req.method !== 'POST' ||
        req.headers.origin !== origin ||
        req.headers['content-type'] !== 'application/json' ||
        req.headers['x-guidekit'] !== '1'
      )
        return reply(403)
      let data = ''
      req.setEncoding('utf8')
      for await (const chunk of req) {
        data += chunk
        if (data.length > 2048) return reply(413)
      }
      const state = await dispatch(JSON.parse(data))
      reply(200, JSON.stringify(state), 'application/json')
    } catch {
      reply(409, '{"error":"rejected"}', 'application/json')
    }
  })
  server.once('close', () => runtime.close())
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', resolve)
  }).catch((error) => {
    runtime.close()
    throw error
  })
  origin = 'http://127.0.0.1:' + server.address().port
  return {
    origin,
    close: () =>
      new Promise((resolve) => {
        server.close(resolve)
        server.closeAllConnections()
      }),
  }
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const app = await launch(process.argv[2])
  console.log('DCC Buddy  ·  ' + app.origin + '/    Ctrl+C to stop')
  process.once('SIGINT', () => app.close())
  process.once('SIGTERM', () => app.close())
}
