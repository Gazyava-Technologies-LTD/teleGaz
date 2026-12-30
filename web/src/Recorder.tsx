import { useEffect, useRef, useState } from 'react'
import { Mic, Square } from 'lucide-react'
import { Button } from '@/components/ui/button'

// Браузер выбирает доступный контейнер (обычно WebM или MP4).
// Полученная запись проходит ту же очередь, что и обычный файл.
export function Recorder({ onFile, onError }: {
  onFile: (file: File) => void
  onError: (message: string) => void
}) {
  const recorder = useRef<MediaRecorder | null>(null)
  const [seconds, setSeconds] = useState<number | null>(null)
  const [pending, setPending] = useState(false)
  const alive = useRef(true)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
      recorder.current?.stream.getTracks().forEach(track => track.stop())
    }
  }, [])

  async function toggle() {
    if (recorder.current) {
      if (recorder.current.state === 'recording') recorder.current.stop()
      return
    }
    onError('')
    if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
      onError('Запись недоступна в этом браузере. Откройте аудиофайл.')
      return
    }
    let stream: MediaStream | undefined
    setPending(true)
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      if (!alive.current) {
        stream.getTracks().forEach(track => track.stop())
        return
      }
      const mic = new MediaRecorder(stream)
      const chunks: Blob[] = []
      const start = Date.now()
      let failed = false
      mic.ondataavailable = ({ data }) => { if (data.size) chunks.push(data) }
      mic.onerror = () => {
        failed = true
        mic.stream.getTracks().forEach(track => track.stop())
        onError('Запись прервалась. Проверьте подключение микрофона.')
      }
      mic.onstop = () => {
        clearInterval(clock)
        recorder.current = null
        mic.stream.getTracks().forEach(track => track.stop())
        if (!alive.current) return
        setSeconds(null)
        if (failed) return
        if (!chunks.length) return onError('Микрофон не записал звук.')
        const type = chunks[0].type || mic.mimeType
        const ext = type.includes('mp4') ? 'm4a' : type.includes('ogg') ? 'ogg' : 'webm'
        const time = new Date(start).toLocaleTimeString('ru-RU').replaceAll(':', '-')
        onFile(new File(chunks, 'Запись ' + time + '.' + ext, { type }))
      }
      mic.start()
      recorder.current = mic
      setSeconds(0)
      const clock = window.setInterval(() => setSeconds(Math.floor((Date.now() - start) / 1000)), 250)
    } catch {
      stream?.getTracks().forEach(track => track.stop())
      onError('Нет доступа к микрофону. Проверьте разрешение на запись в браузере.')
    } finally {
      setPending(false)
    }
  }

  return <Button variant="outline" className={seconds == null ? '' : 'recording'} onClick={toggle} disabled={pending}>
    {seconds == null ? <><Mic />Записать</> : <><Square fill="currentColor" />
      {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')} Стоп</>}
  </Button>
}
