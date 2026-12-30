// Этот Worker — граница между файлом в браузере и распознавателем.
// Единственный fetch здесь получает код WASM с того же сайта. Байты моделей
// проверяет models.ts, звук поступает только через postMessage.
import { UserError, problemOf, describe, type Problem } from './errors.ts'
import type { ModelData } from './models'

type Load = { type: 'load' } & ModelData
type Run = { type: 'run'; id: string; language: 'ru' | 'en' | 'uk'; pcm: Float32Array }
type Request = Load | Run
export type Reply =
  | { type: 'ready' }
  | { type: 'progress'; id: string; progress: number }
  | { type: 'done'; id: string; text: string }
  | { type: 'error'; id?: string; message: string; problem: Problem; fatal?: boolean }

// Прямой ABI из engine/src/lib.rs. После load или run значение 0 означает,
// что в выходном буфере находится описание ошибки.
type Engine = {
  memory: WebAssembly.Memory
  load(asrSize: number, vadSize: number, paraSize: number): number
  run(language: number, sampleCount: number): number
  output_ptr(): number
  output_len(): number
}

const decoder = new TextDecoder('utf-8', { fatal: true })
let engine: Engine | undefined
let ready = false
let loading: Uint8Array[] | undefined
let active: Run | undefined

function send(reply: Reply) {
  self.postMessage(reply)
}

// Rust вызывает эти функции синхронно. При росте памяти WASM старые
// TypedArray перестают действовать, поэтому создаём их заново на каждый вызов.
const input = {
  copy(slot: number, offset: number, pointer: number, count: number) {
    if (!engine) throw new UserError('engineNotReady')
    const memory = engine.memory.buffer
    if (slot === 3) {
      const pcm = active?.pcm
      if (!pcm || offset < 0 || count < 0 || offset + count > pcm.length) {
        throw new UserError('chunk')
      }
      new Float32Array(memory, pointer >>> 0, count).set(pcm.subarray(offset, offset + count))
      return
    }
    const data = loading?.[slot]
    if (!data || offset !== 0 || count !== data.length) {
      throw new UserError('readModel')
    }
    new Uint8Array(memory, pointer >>> 0, count).set(data)
  },
  progress(fraction: number) {
    if (active) send({ type: 'progress', id: active.id, progress: fraction })
  },
}

async function instantiate(): Promise<Engine> {
  // В режиме разработки BASE_URL равен /, а на GitHub Pages — /teleGaz/.
  // Не привязываемся к каталогу, в котором сборщик разместил сам Worker.
  const url = new URL(import.meta.env.BASE_URL + 'engine/telegaz.wasm', self.location.origin)
  const response = await fetch(url)
  if (!response.ok) throw new UserError('engineLoad', String(response.status))
  // arrayBuffer работает и на статических серверах без MIME application/wasm.
  const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), { input })
  return instance.exports as unknown as Engine
}

function output(api: Engine): string {
  return decoder.decode(
    new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len() >>> 0),
  )
}

async function handle(request: Request) {
  if (request.type === 'load') {
    ready = false
    const { asr, vad, para } = request
    if (![asr, vad, para].every(part => part instanceof ArrayBuffer && part.byteLength > 0)) {
      throw new UserError('requireModels')
    }
    engine ??= await instantiate()
    loading = [new Uint8Array(asr), new Uint8Array(vad), new Uint8Array(para)]
    if (!engine.load(asr.byteLength, vad.byteLength, para.byteLength)) {
      throw new Error(output(engine))
    }
    ready = true
    send({ type: 'ready' })
    return
  }
  if (!ready || !engine) throw new UserError('loadFirst')
  if (request.type !== 'run' || !(request.pcm instanceof Float32Array) || !request.pcm.length) {
    throw new UserError('noAudio')
  }
  const language = ['ru', 'en', 'uk'].indexOf(request.language)
  if (language < 0) throw new UserError('language')
  active = request
  send({ type: 'progress', id: request.id, progress: 0 })
  if (!engine.run(language, request.pcm.length)) throw new Error(output(engine))
  const text = output(engine)
  send({ type: 'progress', id: request.id, progress: 1 })
  send({ type: 'done', id: request.id, text })
}

// На первой загрузке fetch асинхронный. Обрабатываем сообщения строго по
// порядку, чтобы run не обогнал load и записи не могли перепутать свой id.
let queue = Promise.resolve()
self.onmessage = ({ data }: MessageEvent<Request>) => {
  queue = queue.then(async () => {
    try {
      await handle(data)
    } catch (error) {
      // После trap нельзя повторно пользоваться прерванным экземпляром WASM.
      if (error instanceof WebAssembly.RuntimeError) {
        engine = undefined
        ready = false
      }
      const problem = problemOf(error, data?.type === 'run' ? 'asr' : 'engineInit')
      // Старые клиенты читают message, сайт переводит problem при показе.
      const message = describe(problem, 'ru')
      if (data?.type === 'run') send({ type: 'error', id: data.id, message, problem, fatal: !ready })
      else send({ type: 'error', message, problem })
    } finally {
      // Обнуляем только ссылки JS. В WASM остаётся одна загруженная модель.
      loading = undefined
      active = undefined
    }
  })
}
