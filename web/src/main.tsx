import { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  ArrowUpRight, Check, CircleAlert, Copy, Cpu, Download, FileArchive, FileAudio2,
  FolderOpen, Languages, LoaderCircle, LockKeyhole, Moon, Pause, Play, Plus,
  RotateCcw, Sun, Upload, X,
} from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { downloadText, downloadZip } from './audio'
import { useQueue, type Clip, type Language } from './queue'
import { modelsCached } from './models'
import { Recorder } from './Recorder'
import { Settings } from './Settings'
import { repo } from './releases'
import { applyLocale, labels, savedLocale } from './locale'
import { describe, problemOf, type Problem } from './errors'
import './style.css'

// Спокойная заставка до выбора записи. Огибающая нарисована в SVG,
// никаких чужих звуков или декоративных аудиофайлов сайт не загружает.
function Wave() {
  const peaks = [6,10,7,17,11,26,34,19,11,16,8,7,12,24,46,34,58,77,52,30,40,22,10,6,9,16,26,42,30,55,67,41,33,19,27,42,20,13,7,10,16,29,18,14,7,9,5]
  return <svg className="wave" viewBox="0 0 504 88" aria-hidden="true">
    {Array.from({ length: 83 }, (_, i) => {
      const height = peaks[i - 18] || (i % 5 === 1 ? 9 : 4)
      return <rect key={i} x={4 + i * 6} y={44 - height / 2} width="3.3" height={height} rx="1.65"
        fill={peaks[i - 18] ? 'currentColor' : 'var(--tick)'} />
    })}
  </svg>
}

function Player({ file, label }: { file: File; label: string }) {
  const ref = useRef<HTMLAudioElement>(null)
  useEffect(() => {
    const url = URL.createObjectURL(file)
    if (ref.current) ref.current.src = url
    return () => URL.revokeObjectURL(url)
  }, [file])
  return <audio controls preload="metadata" ref={ref} aria-label={label} />
}

function StateIcon({ clip }: { clip: Clip }) {
  if (clip.state === 'done') return <Check className="positive" />
  if (clip.state === 'failed') return <CircleAlert className="negative" />
  if (clip.state === 'running') return <LoaderCircle className="animate-spin" />
  return <FileAudio2 />
}

function App() {
  const q = useQueue()
  const [locale, setLocale] = useState(savedLocale)
  const t = labels[locale]
  useEffect(() => applyLocale(locale), [locale])
  const [dark, setDark] = useState(() => {
    try { return (localStorage.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')) === 'dark' }
    catch { return false }
  })
  const [language, setLanguage] = useState<Language>('ru')
  const [selected, setSelected] = useState('')
  const [drag, setDrag] = useState(false)
  const [cached, setCached] = useState(false)
  const [notice, setNotice] = useState<Problem>()
  const alert = q.error ?? notice
  const [copied, setCopied] = useState('')
  const audio = useRef<HTMLInputElement>(null)
  const models = useRef<HTMLInputElement>(null)
  const active = q.clips.find(c => c.id === selected) ?? q.clips[0]
  const done = q.clips.filter(c => c.state === 'done')
  const failed = q.clips.filter(c => c.state === 'failed').length
  const loading = q.model === 'loading'
  const ready = q.model === 'ready'
  const queued = q.clips.length - done.length - failed

  useEffect(() => {
    let current = true
    if (!loading) void modelsCached().then(hit => { if (current) setCached(hit) })
    return () => { current = false }
  }, [loading])

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
    try { localStorage.theme = dark ? 'dark' : 'light' } catch { /* приватное окно */ }
  }, [dark])

  useEffect(() => {
    const tab = document.querySelector<HTMLElement>('.tab[aria-current="true"]')
    const strip = tab?.parentElement
    if (!tab || !strip) return
    // Активная вкладка может уйти за край при повороте телефона или
    // сужении окна. Двигаем только ленту, сохраняя место чтения в редакторе.
    const reveal = () => {
      const current = tab.getBoundingClientRect()
      const visible = strip.getBoundingClientRect()
      if (current.left < visible.left) strip.scrollLeft += current.left - visible.left
      else if (current.right > visible.right) strip.scrollLeft += current.right - visible.right
    }
    reveal()
    const observer = new ResizeObserver(reveal)
    observer.observe(strip)
    return () => observer.disconnect()
  }, [active?.id])

  function add(files: File[], lang: Language) {
    if (!files.length) return
    setNotice(undefined)
    const first = q.add(files, lang)
    if (!active) setSelected(first)
  }

  function close(clip: Clip) {
    if (clip.state === 'done' && clip.text && !confirm(t.confirmClose(clip.file.name))) return
    if (clip === active) {
      const i = q.clips.indexOf(clip)
      setSelected((q.clips[i + 1] ?? q.clips[i - 1])?.id || '')
    }
    q.remove(clip.id)
  }

  async function copy(clip: Clip) {
    try {
      await navigator.clipboard.writeText(clip.text)
      setNotice(undefined)
      setCopied(clip.id)
      window.setTimeout(() => setCopied(''), 1800)
    } catch { setNotice({ code: 'noClipboard' }) }
  }

  function save(zip: boolean) {
    setNotice(undefined)
    try {
      if (zip) downloadZip(done.map(c => ({ name: c.file.name, text: c.text })), t.recording)
      else if (active) downloadText(active.file.name, active.text, t.recording)
    } catch (error) { setNotice(problemOf(error, 'export')) }
  }

  return <div className="page"
    onDragOver={e => { if (e.dataTransfer.types.includes('Files')) { e.preventDefault(); setDrag(true) } }}
    onDragLeave={e => { if (!(e.relatedTarget instanceof Node) || !e.currentTarget.contains(e.relatedTarget)) setDrag(false) }}
    onDrop={e => { e.preventDefault(); setDrag(false); add(Array.from(e.dataTransfer.files), language) }}>
    <input hidden ref={audio} type="file" multiple accept="audio/*,.wav,.mp3,.ogg,.opus,.m4a,.flac,.webm,.mp4"
      onChange={e => { add(Array.from(e.target.files || []), language); e.target.value = '' }} />
    <input hidden ref={models} type="file" multiple accept=".tzf,.onnx,.tpar"
      onChange={e => { if (e.target.files?.length) void q.load(Array.from(e.target.files)); e.target.value = '' }} />
    <header>
      <div className="brand"><img src={import.meta.env.BASE_URL + 'speaker.svg'} alt="" />teleGaz<span>Web</span></div>
      <nav>
        <a href={repo} target="_blank" rel="noreferrer">GitHub <ArrowUpRight size={15} /></a>
        <Button size="icon-sm" variant="ghost" aria-label={t.switchTheme} title={t.switchTheme} onClick={() => setDark(!dark)}>
          {dark ? <Sun /> : <Moon />}
        </Button>
        <Settings locale={locale} setLocale={setLocale} dark={dark} setDark={setDark} />
      </nav>
    </header>
    <main>
      <div className="heading">
        <h1>{t.heading}</h1>
        <Select value={language} onValueChange={value => {
          const lang = value as Language
          setLanguage(lang)
          q.setWaitingLanguage(lang)
        }}>
          <SelectTrigger aria-label={t.speechLabel} title={t.speechHint}>
            <Languages /><SelectValue />
          </SelectTrigger>
          <SelectContent position="popper">
            {Object.entries(t.speech).map(([id, name]) => <SelectItem key={id} value={id}>{name}</SelectItem>)}
          </SelectContent>
        </Select>
      </div>

      <section className={'workspace' + (drag ? ' drag' : '') + (active ? ' opened' : '')}>
        {!active && <div className="empty">
          <Wave />
          <h2>{drag ? t.release : t.drop}</h2>
          <p>{t.dropHint}</p>
        </div>}
        <div className="actions">
          <Button onClick={() => audio.current?.click()}>
            {active ? <><Plus />{t.add}</> : <><Upload />{t.choose}</>}
          </Button>
          <Recorder locale={locale} onFile={file => add([file], language)} onError={setNotice} />
          {active && <div className="summary">
            <span aria-live="polite">{t.summary(done.length, q.clips.length, failed)}</span>
            {queued > 0 && ready && <Button variant="ghost" size="icon-sm"
              aria-label={q.paused ? t.resume : t.pause}
              title={q.paused ? t.resume : t.pause}
              onClick={() => q.setPaused(!q.paused)}>{q.paused ? <Play /> : <Pause />}</Button>}
          </div>}
        </div>
        {!active && <div className="formats">{t.formats}</div>}

        {active && <>
          <div className="tabs" aria-label={t.recordings}>
            {q.clips.map(c => <div key={c.id} className="tab" aria-current={c === active}>
              <button onClick={() => setSelected(c.id)} title={c.file.name}>
                <StateIcon clip={c} /><span>{c.file.name}</span>
                {c.state === 'running' && Math.round(c.progress * 100) + '%'}
              </button>
              <button className="close" aria-label={t.close + ' ' + c.file.name} onClick={() => close(c)}><X /></button>
            </div>)}
          </div>
          <div className="editor">
            <Player file={active.file} label={t.listen} />
            {active.state === 'done'
              ? <textarea key={active.id} aria-label={t.transcript} value={active.text} spellCheck={false}
                  placeholder={t.placeholder}
                  onChange={e => { q.update(active.id, { text: e.target.value }); setCopied('') }} />
              : <div className="waiting" role="status">
                <StateIcon clip={active} />
                {active.state === 'failed' ? <>{active.error && describe(active.error, locale)}
                  <Button size="sm" variant="outline" onClick={() => q.update(active.id, { state: 'waiting', language, progress: 0 })}>
                    <RotateCcw />{t.retry}
                  </Button></>
                  : active.state === 'running' ? <>{t.recognizing} · {Math.round(100 * active.progress)}%
                    <progress value={active.progress} max={1} /></>
                  : loading ? t.waiting : !ready ? (cached ? t.startHint : t.loadHint)
                  : q.paused ? t.paused : t.queued}
              </div>}
            <div className="exports">
              <small>{t.speech[active.language]}{active.state === 'done' && ' · ' + t.words(active.text.match(/\S+/g)?.length || 0)}</small>
              <Button variant="ghost" size="sm" aria-label={t.copy} title={t.copy} disabled={!active.text} onClick={() => copy(active)}>
                {copied === active.id ? <><Check /><span>{t.copied}</span></> : <><Copy /><span>{t.copy}</span></>}
              </Button>
              <Button variant="outline" size="sm" aria-label={t.txt} disabled={active.state !== 'done'}
                onClick={() => save(false)}><Download />TXT</Button>
              <Button size="sm" aria-label={t.zip} title={t.all} disabled={!done.length || !!queued}
                onClick={() => save(true)}>
                <FileArchive />ZIP
              </Button>
            </div>
          </div>
        </>}
      </section>

      <div className="engine">
        <Cpu className="chip" />
        <div className="model-label"><strong>TinyASR <span>INT4</span></strong>
          <span data-testid="status" role="status">{ready ? <><Check size={14} />{t.ready}</> :
            loading ? (q.progress === 1 ? t.starting : t.loading + ' ' + Math.floor(q.progress * 100) + '%') : cached ? t.cached : t.modelSize}</span>
        </div>
        {loading && <progress max={1} value={q.progress} />}
        {!ready && !loading && <Button variant="ghost" size="icon-sm" aria-label={t.openModels}
          title={t.openHint} onClick={() => models.current?.click()}><FolderOpen /></Button>}
        {!ready && <Button className="model-button" variant={active && !loading ? 'default' : 'outline'} data-testid="model"
          onClick={() => loading ? q.reset() : q.load()}>
          {loading ? <><X />{t.cancel}</> : <>{cached ? <Play /> : <Download />}{q.error ? t.retry : cached ? t.start : t.load}{!q.error && <span> {t.model}</span>}</>}
        </Button>}
        {ready && <Button size="sm" variant="ghost" disabled={!!queued} title={t.releaseMemory} onClick={() => q.reset()}>{t.unload}</Button>}
      </div>
      {alert && <div className="message" role="alert">{describe(alert, locale)}</div>}
      <div className="privacy"><LockKeyhole />{t.privacy}</div>
    </main>
    <footer>
      <a className="mx-auto" href={repo + '/releases/latest'}>{t.desktop} <ArrowUpRight size={14} /></a>
    </footer>
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
