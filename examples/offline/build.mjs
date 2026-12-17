import { checkArtifact } from '../../sdk/check-artifact.mjs'
import { build } from 'esbuild'
import { createHash } from 'node:crypto'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const root = resolve(here, '../..')
const read = async (file) => (await readFile(join(root, file), 'utf8')).replaceAll('\r\n', '\n')
const id = process.argv[2] ?? 'static-client'
if (!['static-client', 'wecom'].includes(id)) throw Error('unknown_course')
const course = JSON.parse(await read('examples/' + id + '/course.json'))
const wasmPath = join(root, 'adapters/wasm/target/wasm32-unknown-unknown/release/guidekit_wasm.wasm')
const bytes = await readFile(wasmPath)
checkArtifact(bytes)
const mod = await WebAssembly.compile(bytes)
if (WebAssembly.Module.imports(mod).length) throw Error('unexpected_wasm_import')
const sdk = existsSync(join(root, 'sdk/index.js')) ? '../../sdk/index.js' : '../../sdk/dist/index.js'
const entry = [
  "import { start } from './client.mjs'",
  "import { createHost } from '../" + id + "/host.mjs'",
  "import { createGuideKit } from '" + sdk + "'",
  'start({ createHost, createGuideKit, course: ' +
    JSON.stringify(course) +
    ", base64: '" +
    bytes.toString('base64') +
    "' }).catch(() => {",
  "  document.getElementById('notice').textContent = '无法启动离线练习，请使用支持 WebAssembly 的现代浏览器。'",
  '})',
].join('\n')
const bundled = await build({
  stdin: { contents: entry, resolveDir: here, sourcefile: 'guidekit-offline.js' },
  bundle: true,
  write: false,
  format: 'iife',
  platform: 'browser',
  target: 'es2022',
  charset: 'utf8',
  minify: true,
  legalComments: 'none',
})
const script = bundled.outputFiles[0].text
  .replaceAll(/<\/script/gi, '<\\/script')
  .replaceAll('\r\n', '\n')
const digest = createHash('sha256').update(script).digest('base64')
const policy =
  "default-src 'none'; script-src 'sha256-" +
  digest +
  "' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'"
const style = (await read('sdk/guidekit.css')) + '\n' + (await read('examples/shared/style.css'))
const html = (await read('examples/shared/index.html'))
  .replace(/<link\b[^>]*>/g, '')
  .replace(
    /<script\b[^>]*><\/script>/,
    () =>
      '<meta http-equiv="Content-Security-Policy" content="' + policy + '"><style>' + style + '</style>',
  )
  .replace(
    /<footer>.*?<\/footer>/s,
    '<footer>离线模拟练习 · 无需联网。刷新可恢复本标签页的练习进度。</footer>',
  )
  .replace('</body>', () => '<script>' + script + '</script></body>')
if (
  !html.includes(policy) ||
  !html.includes(script) ||
  /<(script|link)\b[^>]+\b(src|href)=/i.test(html)
) {
  throw Error('unexpected_template')
}
checkArtifact(html)
const out = join(here, 'dist', id + '.html')
await mkdir(dirname(out), { recursive: true })
await writeFile(out, html)
console.log(
  out,
  Buffer.byteLength(html),
  'bytes, SHA-256',
  createHash('sha256').update(html).digest('hex'),
)
