import { UserError } from './errors.ts'
import { strToU8, zipSync } from 'fflate'

const sampleRate = 16_000

// Для обычного моно WAV из teleGaz (16 кГц, PCM16) лишнее декодирование
// может чуть изменить отсчёты. Здесь читаем именно i16 / 32768, как в Rust.
// Для других форматов и нестандартных заголовков оставляем Web Audio.
function readMonoWav(bytes: ArrayBuffer): Float32Array | undefined {
  const view = new DataView(bytes)
  if (bytes.byteLength < 44 || view.getUint32(0) !== 0x52494646 || view.getUint32(8) !== 0x57415645) return
  let formatOk = false
  let offset = 12
  while (offset + 8 <= bytes.byteLength) {
    const tag = view.getUint32(offset)
    const size = view.getUint32(offset + 4, true)
    offset += 8
    if (offset + size > bytes.byteLength) return
    if (tag === 0x666d7420) { // fmt
      if (size < 16 || view.getUint16(offset, true) !== 1 || view.getUint16(offset + 2, true) !== 1 ||
          view.getUint32(offset + 4, true) !== sampleRate || view.getUint16(offset + 12, true) !== 2 ||
          view.getUint16(offset + 14, true) !== 16) return
      formatOk = true
    } else if (tag === 0x64617461 && formatOk && size && size % 2 === 0) { // data
      const samples = new Float32Array(size / 2)
      for (let i = 0; i < samples.length; i++) samples[i] = view.getInt16(offset + 2 * i, true) / 32768
      return samples
    }
    offset += size + (size % 2)
  }
}

// decodeAudioData приводит частоту к частоте контекста. Длина в один кадр
// относится к рендерингу самого контекста, а декодируется вся запись.
// OfflineAudioContext не открывает микрофон и не выводит звук на устройство.
export async function decodeAudio(file: File): Promise<Float32Array> {
  if (!file.size) throw new UserError('emptyFile')
  const bytes = await file.arrayBuffer()
  const exact = readMonoWav(bytes)
  if (exact) return exact
  if (typeof OfflineAudioContext === 'undefined') {
    throw new UserError('noWebAudio')
  }
  const context = new OfflineAudioContext(1, 1, sampleRate)
  let audio: AudioBuffer
  try {
    audio = await context.decodeAudioData(bytes)
  } catch {
    throw new UserError('decode')
  }
  if (!audio.length || !audio.numberOfChannels) throw new UserError('noAudio')
  if (audio.sampleRate !== sampleRate) {
    throw new UserError('sampleRate')
  }

  // Как в настольной версии, усредняем все каналы, включая правый канал
  // стерео. Отдельный буфер можно без копирования передать в Worker.
  const pcm = new Float32Array(audio.length)
  const scale = 1 / audio.numberOfChannels
  for (let channel = 0; channel < audio.numberOfChannels; channel++) {
    const data = audio.getChannelData(channel)
    for (let frame = 0; frame < data.length; frame++) {
      const sample = data[frame]
      if (Number.isFinite(sample)) pcm[frame] += sample * scale
    }
  }
  return pcm
}

// Правила из src/batch_export.rs. Путь пользователя не должен становиться
// путём внутри ZIP. Для «COM1.часть.wav» проверяем имя до первой точки.
const reserved = /^(?:CON|NUL|PRN|AUX|CONIN\$|CONOUT\$|CLOCK\$|(?:COM|LPT)[0-9¹²³])$/i

function stem(name: string, fallback: string): string {
  const leaf = name.slice(Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\')) + 1)
    .trim().normalize('NFC').replace(/^[a-z]:/i, '')
  const dot = leaf.lastIndexOf('.')
  const base = (dot < 0 ? leaf : leaf.slice(0, dot))
    .replace(/[\p{Cc}<>:"|?*\u202a-\u202e\u2066-\u2069\ufeff]/gu, '_')
  // 220 байтов оставляют запас под номер копии и расширение. Обрезаем
  // на границе символа даже для кириллицы и эмодзи.
  let clean = ''
  let used = 0
  for (const char of base) {
    const code = char.codePointAt(0)!
    used += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4
    if (used > 220) break
    clean += char
  }
  clean = clean.replace(/^[.\s]+|[.\s]+$/gu, '') || fallback
  return reserved.test(clean.split('.', 1)[0].trimEnd()) ? '_' + clean : clean
}

function download(name: string, blob: Blob): void {
  const link = document.createElement('a')
  const url = URL.createObjectURL(blob)
  link.href = url
  link.download = name
  link.hidden = true
  document.body.append(link)
  try {
    link.click()
  } finally {
    link.remove()
    // Браузеру нужен живой URL до начала чтения Blob.
    setTimeout(() => URL.revokeObjectURL(url), 60_000)
  }
}

export function downloadText(name: string, text: string, fallback = 'Запись'): void {
  download(stem(name, fallback) + '.txt', new Blob([text], { type: 'text/plain;charset=utf-8' }))
}

// Отделяем сборку архива от кнопки. Этот же код тестируется в Node без DOM.
export function makeZip(items: { name: string; text: string }[], fallback = 'Запись') {
  if (!items.length) throw new UserError('noResults')
  const files: Record<string, Uint8Array> = Object.create(null)
  const taken = new Set<string>()
  const next = new Map<string, number>()
  for (const item of items) {
    const base = stem(item.name, fallback)
    const key = base.toLowerCase()
    let number = next.get(key) ?? 1
    // Если «Голос (2).mp3» уже занял второе имя, выбираем третье.
    let name: string
    do {
      name = base + (number === 1 ? '' : ' (' + number + ')') + '.txt'
      number++
    } while (taken.has(name.toLowerCase()))
    next.set(key, number)
    taken.add(name.toLowerCase())
    files[name] = strToU8(item.text)
  }
  return zipSync(files, { level: 0 })
}

export function downloadZip(items: { name: string; text: string }[], fallback = 'Запись'): void {
  const zip = makeZip(items, fallback)
  download('teleGaz.zip', new Blob([zip], { type: 'application/zip' }))
}
