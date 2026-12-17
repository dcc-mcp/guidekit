import { checkArtifact } from './check-artifact.mjs'
import {
  mkdtempSync,
  readFileSync,
  writeFileSync,
  copyFileSync,
  mkdirSync,
  rmSync,
  realpathSync,
} from 'node:fs'
import { spawnSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join, dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const sdk = dirname(fileURLToPath(import.meta.url))
export function temp(prefix) {
  const base = realpathSync(tmpdir())
  const dir = mkdtempSync(join(base, prefix))
  return {
    dir,
    remove() {
      if (dirname(realpathSync(dir)) !== base) throw Error('unexpected temporary directory')
      rmSync(dir, { recursive: true, force: true })
    },
  }
}
export function npm(cwd, ...args) {
  const run = spawnSync(
    process.execPath,
    [join(sdk, 'npm.cjs'), ...args, '--offline', '--ignore-scripts', '--no-audit', '--no-fund'],
    { cwd, encoding: 'utf8' },
  )
  if (run.status !== 0) throw Error(run.stderr || 'npm_failed')
  return run.stdout
}

// Package an already-built, local Rust engine. Do not mutate the SDK source tree.
export function packRuntime(out = sdk) {
  const wasm = readFileSync(
    join(sdk, '../adapters/wasm/target/wasm32-unknown-unknown/release/guidekit_wasm.wasm'),
  )
  checkArtifact(wasm)
  const module = new WebAssembly.Module(wasm)
  if (
    WebAssembly.Module.imports(module).length ||
    !WebAssembly.Module.exports(module).some((e) => e.name === 'guidekit_handle')
  )
    throw Error('incompatible_runtime')
  const manifest = JSON.parse(readFileSync(join(sdk, 'package.json'), 'utf8'))
  const work = temp('guidekit-pack-')
  try {
    mkdirSync(out, { recursive: true })
    const { name, version, type, license, main, types, exports, files } = manifest
    writeFileSync(
      join(work.dir, 'package.json'),
      JSON.stringify({ name, version, type, license, main, types, exports, files }),
    )
    for (const file of files) copyFileSync(join(sdk, file), join(work.dir, file))
    writeFileSync(join(work.dir, 'engine.js'), "export default '" + wasm.toString('base64') + "'\n")
    const [result] = JSON.parse(npm(work.dir, 'pack', '--json'))
    const archive = join(out, 'dcc-mcp-guidekit-runtime-' + version + '.tgz')
    copyFileSync(join(work.dir, result.filename), archive)
    return archive
  } finally {
    work.remove()
  }
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url))
  console.log(packRuntime())
