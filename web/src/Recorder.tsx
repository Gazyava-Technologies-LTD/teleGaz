import { useEffect, useRef, useState } from 'react'
import { Mic, Square } from 'lucide-react'
import { labels, type Locale } from './locale'
import type { Problem } from './errors'
import { Button } from '@/components/ui/button'

// Браузер выбирает доступный контейнер (обычно WebM или MP4).
// Полученная запись проходит ту же очередь, что и обычный файл.
export function Recorder({ locale, onFile, onError }: {
  locale: Locale
  onFile: (file: File) => void
  onError: (problem?: Problem) => void
}) {
  const t = labels[locale]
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
    onError()
    if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder) {
      onError({ code: 'recordingUnavailable' })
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
        onError({ code: 'recordingStopped' })
      }
      mic.onstop = () => {
        clearInterval(clock)
        recorder.current = null
        mic.stream.getTracks().forEach(track => track.stop())
        if (!alive.current) return
        setSeconds(null)
        if (failed) return
        if (!chunks.length) return onError({ code: 'recordingEmpty' })
        const type = chunks[0].type || mic.mimeType
        const ext = type.includes('mp4') ? 'm4a' : type.includes('ogg') ? 'ogg' : 'webm'
        const time = new Date(start).toTimeString().slice(0, 8).replaceAll(':', '-')
        onFile(new File(chunks, t.recording + ' ' + time + '.' + ext, { type }))
      }
      mic.start()
      recorder.current = mic
      setSeconds(0)
      const clock = window.setInterval(() => setSeconds(Math.floor((Date.now() - start) / 1000)), 250)
    } catch {
      stream?.getTracks().forEach(track => track.stop())
      onError({ code: 'noMic' })
    } finally {
      setPending(false)
    }
  }

  return <Button variant="outline" className={seconds == null ? '' : 'recording'} onClick={toggle} disabled={pending}>
    {seconds == null ? <><Mic />{t.record}</> : <><Square fill="currentColor" />
      {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')} {t.stop}</>}
  </Button>
}
