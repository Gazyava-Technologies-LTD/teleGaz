/// Файлы TinyASR загружаются только после команды пользователя. Модуль
/// не запускает сеть при импорте и не включает веса в сборку Vite.
export type ModelData = { asr: ArrayBuffer; vad: ArrayBuffer; para: ArrayBuffer }

type Part = {
  key: keyof ModelData
  name: string
  bytes: number
  sha256: string
}

// Те же ревизии, что в src/download.rs. У зеркал различаются gzip-заголовки,
// поэтому проверяем именно распакованные файлы, поступающие в распознаватель.
const mirrors = [
  'https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/',
  'https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/',
]

const parts: readonly Part[] = [
  {
    key: 'asr', name: 'en-ru-uk.tzf', bytes: 38_257_705,
    sha256: '78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69',
  },
  {
    key: 'vad', name: 'silero_vad.onnx', bytes: 2_204_103,
    sha256: 'f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31',
  },
  {
    key: 'para', name: 'tinypar.tpar', bytes: 809_036,
    sha256: '0a1d94dd4580a67ba3a38946ff66681e2640bf02e411604410a12b6103896ac9',
  },
]

const total = parts.reduce((sum, part) => sum + part.bytes, 0)
const cacheName = 'telegaz-tinyasr-v1'

function checkSize(part: Part, size: number) {
  if (size !== part.bytes) throw new Error(`У файла ${part.name} неверный размер.`)
}

function requireSecureOrigin() {
  if (!globalThis.crypto?.subtle) {
    throw new Error('Для проверки моделей откройте teleGaz по HTTPS или на localhost.')
  }
}

async function verify(part: Part, data: ArrayBuffer): Promise<ArrayBuffer> {
  checkSize(part, data.byteLength)
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', data))
  const hex = Array.from(hash, byte => byte.toString(16).padStart(2, '0')).join('')
  if (hex !== part.sha256) throw new Error(`У файла ${part.name} не совпадает SHA-256.`)
  return data
}

// В приватном режиме браузер может запретить Cache Storage. В этом случае
// проверенные модели всё равно работают в памяти до закрытия страницы.
async function openCache(): Promise<Cache | undefined> {
  try {
    return await globalThis.caches?.open(cacheName)
  } catch {
    return undefined
  }
}

// Ключ используется только в Cache Storage. Сетевых запросов по нему нет.
function cacheKey(part: Part): string {
  return new URL(`./__telegaz_models__/${part.sha256}/${part.name}`, location.href).href
}

// Проверяем только наличие данных, без загрузки или чтения 41 МБ в память.
// При запуске повторно проверим размер и контрольные суммы всех частей.
export async function modelsCached() {
  const cache = await openCache()
  if (!cache) return false
  try {
    const keys = new Set((await cache.keys()).map(key => key.url))
    return parts.every(part => keys.has(cacheKey(part)))
  } catch { return false }
}

async function remember(cache: Cache | undefined, part: Part, data: ArrayBuffer) {
  if (!cache) return
  try {
    await cache.put(cacheKey(part), new Response(data))
  } catch {
    // Например, кончилась квота на диске. Повторять загрузку сейчас не нужно.
  }
}

// Читаем поток в буфер известной длины. Даже повреждённый архив не должен
// распаковаться в неограниченный объём памяти. Тот же путь проверяет и кэш.
async function read(
  response: Response,
  part: Part,
  compressed: boolean,
  report: (bytes: number) => void,
  signal: AbortSignal,
): Promise<ArrayBuffer> {
  if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}`)
  const stream = compressed
    ? response.body.pipeThrough(new DecompressionStream('gzip'), { signal })
    : response.body
  const reader = stream.getReader()
  const data = new Uint8Array(part.bytes)
  let written = 0
  try {
    for (;;) {
      signal.throwIfAborted()
      const { done, value } = await reader.read()
      if (done) break
      if (value.length > part.bytes - written) throw new Error(`Файл ${part.name} слишком большой.`)
      data.set(value, written)
      written += value.length
      report(written)
    }
  } catch (error) {
    await reader.cancel().catch(() => undefined)
    throw error
  } finally {
    reader.releaseLock()
  }
  return verify(part, data.buffer)
}

async function loadPart(
  cache: Cache | undefined,
  part: Part,
  report: (bytes: number) => void,
  signal: AbortSignal,
): Promise<ArrayBuffer> {
  signal.throwIfAborted()
  if (cache) {
    try {
      const hit = await cache.match(cacheKey(part))
      if (hit) return await read(hit, part, false, report, signal)
    } catch {
      signal.throwIfAborted()
      // После успешного запроса заменяем повреждённую копию.
    }
  }

  const sources = mirrors.map(base => ({ url: base + part.name + '.gz', gzip: true }))
  // Автономный сервер разработчика может раздавать уже распакованные веса.
  // На публичном сайте не запрашиваем несуществующие файлы своего проекта.
  if (['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    sources.unshift({ url: `${import.meta.env.BASE_URL}models/${part.name}`, gzip: false })
  }

  let detail = ''
  for (const source of sources) {
    signal.throwIfAborted()
    if (source.gzip && typeof DecompressionStream === 'undefined') {
      throw new Error('Браузер не поддерживает распаковку gzip. Выберите три разархивированных файла вручную.')
    }
    try {
      const response = await fetch(source.url, {
        signal, credentials: 'omit', referrerPolicy: 'no-referrer', cache: 'no-store',
      })
      const data = await read(response, part, source.gzip, report, signal)
      signal.throwIfAborted()
      await remember(cache, part, data)
      return data
    } catch (error) {
      // Отмена пользователем прекращает все попытки, включая запасной сервер.
      signal.throwIfAborted()
      detail = error instanceof Error ? error.message : ''
    }
  }
  throw new Error(`Не удалось загрузить ${part.name}. ${detail} Можно выбрать файлы вручную.`)
}

export async function loadModels(
  progress: (fraction: number) => void,
  signal: AbortSignal,
): Promise<ModelData> {
  signal.throwIfAborted()
  requireSecureOrigin()
  progress(0)
  const cache = await openCache()
  const result = {} as ModelData
  let complete = 0
  let last = 0
  // Последовательная загрузка позволяет повторно использовать уже готовые
  // части и не держать три распаковываемых архива одновременно.
  for (const part of parts) {
    result[part.key] = await loadPart(cache, part, bytes => {
      // При переключении зеркала прогресс не отступает. Оставляем 1% на SHA.
      const fraction = Math.min(0.99, (complete + bytes) / total)
      if (fraction - last >= 0.001) {
        last = fraction
        progress(fraction)
      }
    }, signal)
    signal.throwIfAborted()
    complete += part.bytes
  }
  progress(1)
  return result
}

export async function importModels(files: File[]): Promise<ModelData> {
  requireSecureOrigin()
  // При ручном импорте читаем только три явно выбранных файла. Сначала
  // проверяем комплект целиком, затем кэшируем его без обращений к зеркалам.
  const selected = parts.map(part => {
    const matches = files.filter(file => file.name.toLowerCase() === part.name)
    const file = matches[0]
    if (!file || matches.length !== 1) throw new Error(`Выберите один файл ${part.name}.`)
    checkSize(part, file.size)
    return { part, file }
  })
  const result = {} as ModelData
  for (const { part, file } of selected) {
    result[part.key] = await verify(part, await file.arrayBuffer())
  }
  const cache = await openCache()
  for (const part of parts) await remember(cache, part, result[part.key])
  return result
}
