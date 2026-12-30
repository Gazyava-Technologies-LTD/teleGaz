import { useEffect, useRef, useState } from 'react'
import { decodeAudio } from './audio'
import { importModels, loadModels } from './models'
import { problemOf, type Problem } from './errors.ts'
import type { Reply } from './asr.worker'

export type Language = 'ru' | 'en' | 'uk'
export type Clip = {
  id: string
  file: File
  language: Language
  state: 'waiting' | 'running' | 'done' | 'failed'
  progress: number
  text: string
  error?: Problem
}
let nextId = 0
type Model = 'idle' | 'loading' | 'ready'

// В памяти храним ссылки на File. Декодируем по одному файлу, а память
// с результатом декодирования отдаём Worker без дополнительной копии.
export function useQueue() {
  const [clips, setClips] = useState<Clip[]>([])
  const [model, setModel] = useState<Model>('idle')
  const [progress, setProgress] = useState(0)
  const [error, setError] = useState<Problem>()
  const [paused, setPaused] = useState(false)
  const worker = useRef<Worker | null>(null)
  const loading = useRef<AbortController | null>(null)
  const busy = useRef<string | null>(null)

  function update(id: string, change: Partial<Clip>) {
    setClips(list => list.map(clip => clip.id === id ? { ...clip, ...change } : clip))
  }

  function reset(reason?: Problem) {
    loading.current?.abort()
    loading.current = null
    worker.current?.terminate()
    worker.current = null
    if (busy.current) update(busy.current, { state: 'waiting', progress: 0 })
    busy.current = null
    setModel('idle')
    setProgress(0)
    setError(reason)
  }

  async function load(files?: File[]) {
    reset()
    const request = new AbortController()
    loading.current = request
    setModel('loading')
    try {
      const weights = files
        ? await importModels(files)
        : await loadModels(p => { if (!request.signal.aborted) setProgress(p) }, request.signal)
      if (request.signal.aborted) return
      setProgress(1)
      const current = new Worker(new URL('./asr.worker.ts', import.meta.url), { type: 'module' })
      worker.current = current
      current.onerror = () => {
        if (worker.current === current) reset({ code: 'engineStopped' })
      }
      current.onmessage = ({ data }: MessageEvent<Reply>) => {
        if (worker.current !== current) return
        if (data.type === 'ready') {
          loading.current = null
          setModel('ready')
        } else if (data.type === 'error' && !data.id) {
          reset(data.problem)
        } else if (data.id && data.id === busy.current) {
          if (data.type === 'progress') {
            update(data.id, { progress: data.progress })
          } else {
            // Закрытие вкладки удаляет только её запись из списка.
            // Поздний ответ по старому id не меняет соседнюю расшифровку.
            busy.current = null
            if (data.type === 'done') update(data.id, { state: 'done', text: data.text, progress: 1 })
            else {
              update(data.id, { state: 'failed', error: data.problem })
              if (data.fatal) reset({ code: 'reload' })
            }
          }
        }
      }
      current.postMessage({ type: 'load', ...weights }, [weights.asr, weights.vad, weights.para])
    } catch (e) {
      if (!request.signal.aborted) reset(problemOf(e, 'readModel'))
    }
  }

  useEffect(() => {
    const current = worker.current
    if (model !== 'ready' || !current || busy.current || paused) return
    const next = clips.find(clip => clip.state === 'waiting')
    if (!next) return
    const { id, file, language } = next
    busy.current = id
    update(id, { state: 'running' })
    decodeAudio(file).then(pcm => {
      if (current === worker.current && busy.current === id) {
        current.postMessage({ type: 'run', id, language, pcm }, [pcm.buffer])
      }
    }).catch(e => {
      if (current !== worker.current || busy.current !== id) return
      busy.current = null
      update(id, { state: 'failed', error: problemOf(e, 'decode') })
    })
  }, [model, clips, paused])

  useEffect(() => () => {
    loading.current?.abort()
    worker.current?.terminate()
  }, [])

  // Меняем язык только у тех записей, которые ещё не попали в Worker.
  function setWaitingLanguage(language: Language) {
    setClips(list => list.map(clip => clip.state === 'waiting' && clip.id !== busy.current
      ? { ...clip, language } : clip))
  }

  function add(files: File[], language: Language) {
    const batch = files.map<Clip>(file => ({
      file, language, id: String(++nextId), state: 'waiting', progress: 0, text: '',
    }))
    setClips(list => list.concat(batch))
    return batch[0]?.id
  }

  function remove(id: string) {
    setClips(list => list.filter(clip => clip.id !== id))
  }

  return { clips, add, remove, update, setWaitingLanguage, error, progress, model, load, reset, paused, setPaused }
}
