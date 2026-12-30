// Запускается одинаково из PowerShell и Unix. Пути вычисляются относительно
// скрипта, поэтому текущая папка и пробелы в её имени значения не имеют.
import { spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const engine = fileURLToPath(new URL('.', import.meta.url))
const project = resolve(engine, '../..')
const out = resolve(engine, '../public/engine')
const target = join(engine, 'target')
const arch = 'wasm32-unknown-unknown'
const flags = [
  '-C', 'target-feature=+simd128',
  '--remap-path-prefix=' + homedir() + '=/user',
  '--remap-path-prefix=' + project + '=/telegaz',
]
const build = spawnSync('cargo', [
  'build', '--offline', '--locked', '--release', '--target', arch, '--target-dir', target,
], {
  cwd: engine,
  stdio: 'inherit',
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') },
})
if (build.error) throw build.error
if (build.status !== 0) process.exit(build.status ?? 1)

const bytes = readFileSync(join(target, arch, 'release/telegaz_web_engine.wasm'))
const module = new WebAssembly.Module(bytes)
const imports = WebAssembly.Module.imports(module).map(i => i.module + '.' + i.name).sort()
if (imports.join(',') !== 'input.copy,input.progress') {
  throw new Error('Проверьте импорты WebAssembly: ' + imports.join(', '))
}
for (const path of [project, homedir()]) {
  if (bytes.includes(path) || bytes.includes(path.replaceAll('\\', '/'))) {
    throw new Error('Путь сборки попал в WASM')
  }
}
mkdirSync(out, { recursive: true })
writeFileSync(join(out, 'telegaz.wasm'), bytes)
console.log('web/public/engine/telegaz.wasm · ' + bytes.length + ' bytes')
