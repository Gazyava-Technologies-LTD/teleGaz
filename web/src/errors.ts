import type { Locale } from './locale'

// Вкладки могут жить дольше выбранного языка. Поэтому в очереди и в ответе
// Worker сохраняем код ошибки. Текст подбирается при каждом рендере.
// Единственная подстановка — известное приложению имя части модели или HTTP-код.
const errors = {
  noClipboard: ['Нет доступа к буферу обмена. Выделите текст и скопируйте вручную.', 'Clipboard access denied. Select and copy the text manually.'],
  recordingUnavailable: ['Запись недоступна в этом браузере. Откройте аудиофайл.', 'Recording is unavailable in this browser. Open an audio file.'],
  recordingStopped: ['Запись прервалась. Проверьте подключение микрофона.', 'Recording was interrupted. Check your microphone connection.'],
  recordingEmpty: ['Микрофон не записал звук.', 'The microphone did not record any audio.'],
  noMic: ['Нет доступа к микрофону. Проверьте разрешение на запись в браузере.', 'Microphone access denied. Check your browser permissions.'],
  emptyFile: ['В файле нет звука.', 'The file contains no audio.'],
  noWebAudio: ['Этот браузер не поддерживает декодирование через Web Audio.', 'This browser cannot decode audio with Web Audio.'],
  decode: ['Не удалось прочитать аудио. Проверьте файл или попробуйте WAV PCM.', 'Could not read the audio. Check the file or try a PCM WAV.'],
  noAudio: ['В записи нет звука.', 'The recording contains no audio.'],
  sampleRate: ['Не удалось преобразовать запись в 16 кГц.', 'Could not convert the recording to 16 kHz.'],
  noResults: ['Нет расшифровок для экспорта.', 'There are no transcripts to export.'],
  export: ['Не удалось сохранить текст. Проверьте доступную память и повторите попытку.', 'Could not save the text. Check available memory and try again.'],
  size: ['У файла {value} неверный размер.', 'Unexpected size for {value}.'],
  secure: ['Для проверки моделей откройте teleGaz по HTTPS или на localhost.', 'Open teleGaz over HTTPS or on localhost to verify model files.'],
  checksum: ['У файла {value} не совпадает SHA-256.', 'SHA-256 mismatch for {value}.'],
  tooLarge: ['Файл {value} слишком большой.', 'The file {value} is too large.'],
  gzip: ['Браузер не поддерживает распаковку gzip. Выберите три разархивированных файла вручную.', 'Your browser cannot decompress gzip data. Select the three extracted files manually.'],
  download: ['Не удалось загрузить {value}. Можно выбрать файлы вручную.', 'Could not download {value}. You can choose the files manually.'],
  missing: ['Выберите один файл {value}.', 'Select exactly one {value} file.'],
  readModel: ['Не удалось прочитать файл модели.', 'Could not read the model file.'],
  engineStopped: ['Движок остановился. Откройте модель заново.', 'The engine stopped. Reload the model.'],
  engineInit: ['Не удалось запустить TinyASR. Проверьте поддержку WebAssembly SIMD и доступную память.', 'Could not start TinyASR. Check WebAssembly SIMD support and available memory.'],
  engineLoad: ['Не удалось загрузить TinyASR WASM. HTTP {value}', 'Could not load TinyASR WASM. HTTP {value}'],
  engineNotReady: ['Движок не запущен.', 'The engine is not running.'],
  requireModels: ['Для запуска нужны три распакованных файла TinyASR, Silero VAD и TinyPar.', 'Select the three extracted TinyASR, Silero VAD and TinyPar files.'],
  loadFirst: ['Сначала загрузите модель.', 'Load the model first.'],
  reload: ['Нужно заново открыть модель.', 'Reload the model to continue.'],
  chunk: ['Не удалось прочитать фрагмент записи.', 'Could not read part of the recording.'],
  language: ['Выберите русский, английский или украинский язык.', 'Select Russian, English or Ukrainian.'],
  asr: ['Не удалось распознать речь. Проверьте запись и повторите попытку.', 'Could not transcribe the audio. Check the recording and try again.'],
} as const

type Code = keyof typeof errors
export type Problem = { code: Code; value?: string }

export function describe(problem: Problem, locale: Locale): string {
  return errors[problem.code][locale === 'ru' ? 0 : 1].replace('{value}', problem.value ?? '')
}

export class UserError extends Error {
  readonly problem: Problem

  constructor(code: Code, value?: string) {
    // Без интерфейса (например, в тестах Node) сохраняем читаемый текст.
    super(describe({ code, value }, 'ru'))
    this.problem = { code, value }
  }
}

// DOMException и внутренние сообщения WASM зависят от движка браузера.
// Для них возвращаем подсказку на языке интерфейса без диагностических данных.
export function problemOf(error: unknown, fallback: Code): Problem {
  return error instanceof UserError ? error.problem : { code: fallback }
}
