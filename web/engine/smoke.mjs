// Проверка без браузера, сети и файлообменных сервисов. Исполняем тот же
// TypeScript, что в сборке Vite. Встроенный Node подставляет только адрес
// сайта, чтение локального .wasm и каналы сообщений Worker.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { basename, join } from 'node:path'
import { isMainThread, parentPort, Worker, workerData } from 'node:worker_threads'

function readPcm(path) {
  const wav = readFileSync(path)
  assert.equal(wav.toString('ascii', 0, 4), 'RIFF')
  assert.equal(wav.toString('ascii', 8, 12), 'WAVE')
  // Между форматом и звуком могут быть дополнительные чанки RIFF.
  const chunks = new Map()
  for (let i = 12; i + 8 <= wav.length;) {
    const bytes = wav.readUInt32LE(i + 4)
    assert.ok(i + 8 + bytes <= wav.length)
    chunks.set(wav.toString('ascii', i, i + 4), wav.subarray(i + 8, i + 8 + bytes))
    i += 8 + bytes + (bytes % 2)
  }
  const fmt = chunks.get('fmt ')
  const data = chunks.get('data')
  assert.ok(fmt && data, 'В WAV нет блока формата или звука')
  assert.equal(fmt.readUInt16LE(0), 1, 'Нужен PCM WAV')
  assert.equal(fmt.readUInt16LE(2), 1, 'Нужна запись моно')
  assert.equal(fmt.readUInt32LE(4), 16_000, 'Нужна запись 16 кГц')
  assert.equal(fmt.readUInt16LE(14), 16, 'Нужен PCM16')
  const pcm = new Float32Array(data.length / 2)
  for (let i = 0; i < pcm.length; i++) pcm[i] = data.readInt16LE(i * 2) / 32768
  return pcm
}

async function worker() {
  globalThis.self = globalThis
  globalThis.location = { origin: 'https://test.invalid' }
  globalThis.postMessage = reply => parentPort.postMessage(reply)
  globalThis.fetch = async url => {
    assert.equal(url.href, location.origin + workerData.base + 'engine/telegaz.wasm')
    return new Response(readFileSync(new URL('../public/engine/telegaz.wasm', import.meta.url)))
  }
  const source = readFileSync(new URL('../src/asr.worker.ts', import.meta.url), 'utf8')
  // data: URL не имеет каталога для относительного импорта. Преобразуем
  // вместе с Worker тот же модуль ошибок, который Vite включает в сайт.
  const toUrl = code => 'data:text/javascript;base64,' + Buffer.from(code).toString('base64')
  const errors = readFileSync(new URL('../src/errors.ts', import.meta.url), 'utf8')
  const js = stripTypeScriptTypes(source)
    .replace("'./errors.ts'", JSON.stringify(toUrl(stripTypeScriptTypes(errors))))
    .replaceAll('import.meta.env.BASE_URL', JSON.stringify(workerData.base))
  await import(toUrl(js))
  parentPort.on('message', data => self.onmessage({ data }))
}

async function check(base, models, path) {
  const read = name => Uint8Array.from(readFileSync(join(models, name))).buffer
  const asr = read('en-ru-uk.tzf')
  const vad = read('silero_vad.onnx')
  const para = read('tinypar.tpar')
  const pcm = readPcm(path)
  const w = new Worker(new URL(import.meta.url), { workerData: { base } })
  const start = performance.now()
  let timer
  try {
    const transcript = await new Promise((resolve, reject) => {
      let ready = false
      let rejectedEmpty = false
      let first
      let progress = -1
      timer = setTimeout(() => reject(new Error('Worker не завершил распознавание за 120 с')), 120_000)
      w.on('error', reject)
      w.on('message', message => {
        try {
          if (message.type === 'error') {
            if (message.id === 'empty' && message.message) {
              assert.ok(first && !rejectedEmpty)
              rejectedEmpty = true
              return
            }
            throw new Error(message.message)
          }
          if (message.type === 'ready') {
            assert.equal(ready, false)
            ready = true
            return
          }
          assert.ok(ready)
          assert.equal(message.id, first === undefined ? 'speech' : 'silence')
          if (message.type === 'progress') {
            const value = message.progress
            assert.ok(value >= 0 && value <= 1 && value >= progress)
            if (progress === -1) assert.equal(value, 0)
            progress = value
            return
          }
          assert.equal(message.type, 'done')
          assert.equal(progress, 1)
          if (message.id === 'speech') {
            assert.ok(message.text.trim().length > 0, 'Пустая расшифровка речевой записи')
            first = message.text
            progress = -1
          } else {
            assert.ok(rejectedEmpty, 'Ожидалась ошибка для записи без отсчётов')
            assert.equal(message.text, '', 'Текст предыдущей записи перешёл в тишину')
            resolve(first)
          }
        } catch (error) {
          reject(error)
        }
      })
      // Сообщения отправляем подряд, без ожидания ready и done.
      w.postMessage({ type: 'load', asr, vad, para }, [asr, vad, para])
      w.postMessage({ type: 'run', id: 'speech', language: 'ru', pcm }, [pcm.buffer])
      w.postMessage({ type: 'run', id: 'empty', language: 'uk', pcm: new Float32Array() })
      w.postMessage({ type: 'run', id: 'silence', language: 'en', pcm: new Float32Array(16_000) })
    })
    console.log(base, '· Worker + WASM ·', transcript.length, 'characters ·', Math.round(performance.now() - start), 'ms')
    return transcript
  } finally {
    clearTimeout(timer)
    await w.terminate()
  }
}

if (!isMainThread) {
  await worker()
} else {
  const [models = process.env.TELEGAZ_MODELS, wav = process.env.TELEGAZ_WAV, desktop] = process.argv.slice(2)
  assert.ok(models && wav, 'node smoke.mjs <models> <speech.wav> [INT4.jsonl]')
  const local = await check('/', models, wav)
  const pages = await check('/teleGaz/', models, wav)
  assert.equal(local, pages)
  if (desktop) {
    const expected = readFileSync(desktop, 'utf8').trim().split(/\r?\n/)
      .map(line => JSON.parse(line)).find(item => item.group === 'fleurs' && item.file === basename(wav))
    assert.ok(expected, 'В INT4.jsonl нет такой записи')
    assert.ok(local === expected.text, 'Текст в браузере отличается от настольного результата')
    console.log('Desktop INT4 and browser output match')
  }
}
