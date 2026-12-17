import { copyFileSync, writeFileSync, readFileSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import ts from 'typescript'
import { sdk, temp, packRuntime, npm } from './pack-runtime.mjs'

const work = temp('guidekit-consumer-')
try {
  const cwd = work.dir
  const archive = packRuntime(cwd)
  writeFileSync(join(cwd, 'package.json'), JSON.stringify({ private: true, type: 'module' }))
  npm(cwd, 'install', '--no-save', archive)
  const pkg = join(cwd, 'node_modules/@dcc-mcp/guidekit')
  if (existsSync(join(pkg, 'examples'))) throw Error('unexpected examples')
  for (const name of ['runtime.js', 'surface.js', 'runtime-node.js', 'wasm.js']) {
    if (readFileSync(join(pkg, name), 'utf8').includes('examples/')) throw Error('example_dependency')
  }
  const entry = join(cwd, 'consumer.ts')
  copyFileSync(join(sdk, 'consumer.ts'), entry)
  const program = ts.createProgram([entry], {
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.NodeNext,
    moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true,
    noEmitOnError: true,
    types: [],
  })
  const result = program.emit()
  if (result.emitSkipped)
    throw Error(
      ts.formatDiagnostics(result.diagnostics, {
        getCanonicalFileName: (f) => f,
        getCurrentDirectory: () => cwd,
        getNewLine: () => '\n',
      }),
    )
  await import(pathToFileURL(join(cwd, 'consumer.js')))
} finally {
  work.remove()
}
