// Keep npm and lifecycle scripts on the same VX-managed Node installation.
const path = require('node:path')
const dir = path.dirname(process.execPath)
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => k.toLowerCase() !== 'path'))
env.PATH =
  process.platform === 'win32'
    ? [dir, path.join(process.env.SystemRoot, 'System32'), process.env.SystemRoot].join(path.delimiter)
    : dir + path.delimiter + process.env.PATH
const cli =
  process.platform === 'win32'
    ? 'node_modules/npm/bin/npm-cli.js'
    : '../lib/node_modules/npm/bin/npm-cli.js'
const result = require('node:child_process').spawnSync(
  process.execPath,
  [path.resolve(dir, cli), ...process.argv.slice(2)],
  { env, stdio: 'inherit' },
)
process.exitCode = result.status ?? 1
