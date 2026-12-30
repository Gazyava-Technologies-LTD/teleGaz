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
import './style.css'

const repo = 'https://github.com/Gazyava-Technologies-LTD/teleGaz'
const languages = { ru: 'Русский', en: 'English', uk: 'Українська' }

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

function Player({ file }: { file: File }) {
  const ref = useRef<HTMLAudioElement>(null)
  useEffect(() => {
    const url = URL.createObjectURL(file)
    if (ref.current) ref.current.src = url
    return () => URL.revokeObjectURL(url)
  }, [file])
  return <audio controls preload="metadata" ref={ref} aria-label="Прослушать запись" />
}

function StateIcon({ clip }: { clip: Clip }) {
  if (clip.state === 'done') return <Check className="positive" />
  if (clip.state === 'failed') return <CircleAlert className="negative" />
  if (clip.state === 'running') return <LoaderCircle className="animate-spin" />
  return <FileAudio2 />
}

function App() {
  const q = useQueue()
  const [dark, setDark] = useState(() => {
    try { return (localStorage.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')) === 'dark' }
    catch { return false }
  })
  const [language, setLanguage] = useState<Language>('ru')
  const [selected, setSelected] = useState('')
  const [drag, setDrag] = useState(false)
  const [cached, setCached] = useState(false)
  const [notice, setNotice] = useState('')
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
    document.querySelector('.tab[aria-current="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [active?.id])

  function add(files: File[], lang: Language) {
    if (!files.length) return
    setNotice('')
    const first = q.add(files, lang)
    if (!active) setSelected(first)
  }

  function close(clip: Clip) {
    if (clip.state === 'done' && clip.text && !confirm('Закрыть «' + clip.file.name + '»? Несохранённые правки будут потеряны.')) return
    if (clip === active) {
      const i = q.clips.indexOf(clip)
      setSelected((q.clips[i + 1] ?? q.clips[i - 1])?.id || '')
    }
    q.remove(clip.id)
  }

  async function copy(clip: Clip) {
    try {
      await navigator.clipboard.writeText(clip.text)
      setNotice('')
      setCopied(clip.id)
      window.setTimeout(() => setCopied(''), 1800)
    } catch { setNotice('Нет доступа к буферу обмена. Выделите текст и скопируйте вручную.') }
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
        <Button size="icon-sm" variant="ghost" aria-label="Сменить тему" title="Сменить тему" onClick={() => setDark(!dark)}>
          {dark ? <Sun /> : <Moon />}
        </Button>
      </nav>
    </header>
    <main>
      <div className="heading">
        <h1>Расшифровка</h1>
        <Select value={language} onValueChange={value => {
          const lang = value as Language
          setLanguage(lang)
          q.setWaitingLanguage(lang)
        }}>
          <SelectTrigger aria-label="Язык новых записей" title="Язык новых и ожидающих записей">
            <Languages /><SelectValue />
          </SelectTrigger>
          <SelectContent position="popper">
            {Object.entries(languages).map(([id, name]) => <SelectItem key={id} value={id}>{name}</SelectItem>)}
          </SelectContent>
        </Select>
      </div>

      <section className={'workspace' + (drag ? ' drag' : '') + (active ? ' opened' : '')}>
        {!active && <div className="empty">
          <Wave />
          <h2>{drag ? 'Отпустите файлы' : 'Перетащите аудио сюда'}</h2>
          <p>Один файл или несколько сразу</p>
        </div>}
        <div className="actions">
          <Button onClick={() => audio.current?.click()}>
            {active ? <><Plus />Добавить</> : <><Upload />Выбрать файлы</>}
          </Button>
          <Recorder onFile={file => add([file], language)} onError={setNotice} />
          {active && <div className="summary">
            <span aria-live="polite">Готово {done.length} из {q.clips.length}{failed > 0 && ' · Ошибок ' + failed}</span>
            {queued > 0 && ready && <Button variant="ghost" size="icon-sm"
              aria-label={q.paused ? 'Продолжить очередь' : 'Пауза после текущего файла'}
              title={q.paused ? 'Продолжить очередь' : 'Пауза после текущего файла'}
              onClick={() => q.setPaused(!q.paused)}>{q.paused ? <Play /> : <Pause />}</Button>}
          </div>}
        </div>
        {!active && <div className="formats">WAV, MP3, M4A, OGG, FLAC и другие</div>}

        {active && <>
          <div className="tabs" aria-label="Записи">
            {q.clips.map(c => <div key={c.id} className="tab" aria-current={c === active}>
              <button onClick={() => setSelected(c.id)} title={c.file.name}>
                <StateIcon clip={c} /><span>{c.file.name}</span>
                {c.state === 'running' && Math.round(c.progress * 100) + '%'}
              </button>
              <button className="close" aria-label={'Закрыть ' + c.file.name} onClick={() => close(c)}><X /></button>
            </div>)}
          </div>
          <div className="editor">
            <Player file={active.file} />
            {active.state === 'done'
              ? <textarea key={active.id} aria-label="Текст расшифровки" value={active.text} spellCheck={false}
                  placeholder="Речь не обнаружена. Здесь можно ввести текст."
                  onChange={e => { q.update(active.id, { text: e.target.value }); setCopied('') }} />
              : <div className="waiting" role="status">
                <StateIcon clip={active} />
                {active.state === 'failed' ? <>{active.error}
                  <Button size="sm" variant="outline" onClick={() => q.update(active.id, { state: 'waiting', language, progress: 0 })}>
                    <RotateCcw />Повторить
                  </Button></>
                  : active.state === 'running' ? <>Распознаём речь · {Math.round(100 * active.progress)}%
                    <progress value={active.progress} max={1} /></>
                  : loading ? 'Ожидание модели…' : !ready ? (cached ? 'Запустите модель ниже для начала расшифровки.' : 'Загрузите модель ниже для начала расшифровки.')
                  : q.paused ? 'Очередь на паузе' : 'В очереди'}
              </div>}
            <div className="exports">
              <small>{languages[active.language]}{active.state === 'done' && ' · ' + (active.text.match(/\S+/g)?.length || 0) + ' сл.'}</small>
              <Button variant="ghost" size="sm" aria-label="Копировать" title="Копировать" disabled={!active.text} onClick={() => copy(active)}>
                {copied === active.id ? <><Check /><span>Готово</span></> : <><Copy /><span>Копировать</span></>}
              </Button>
              <Button variant="outline" size="sm" aria-label="Скачать TXT" disabled={active.state !== 'done'}
                onClick={() => downloadText(active.file.name, active.text)}><Download />TXT</Button>
              <Button size="sm" aria-label="Скачать ZIP" title="Скачать все готовые тексты" disabled={!done.length || !!queued}
                onClick={() => downloadZip(done.map(c => ({ name: c.file.name, text: c.text })))}>
                <FileArchive />ZIP
              </Button>
            </div>
          </div>
        </>}
      </section>

      <div className="engine">
        <Cpu className="chip" />
        <div className="model-label"><strong>TinyASR <span>INT4</span></strong>
          <span data-testid="status" role="status">{ready ? <><Check size={14} />Готова</> :
            loading ? (q.progress === 1 ? 'Запускаем…' : 'Загружаем ' + Math.floor(q.progress * 100) + '%') : cached ? 'Сохранена в браузере' : 'Модель речи · 36 МБ'}</span>
        </div>
        {loading && <progress max={1} value={q.progress} />}
        {!ready && !loading && <Button variant="ghost" size="icon-sm" aria-label="Выбрать файлы модели"
          title="Открыть en-ru-uk.tzf, tinypar.tpar и silero_vad.onnx с диска" onClick={() => models.current?.click()}><FolderOpen /></Button>}
        {!ready && <Button className="model-button" variant={active && !loading ? 'default' : 'outline'} data-testid="model"
          onClick={() => loading ? q.reset() : q.load()}>
          {loading ? <><X />Отмена</> : <>{cached ? <Play /> : <Download />}{q.error ? 'Повторить' : cached ? 'Запустить' : 'Загрузить'}{!q.error && <span> модель</span>}</>}
        </Button>}
        {ready && <Button size="sm" variant="ghost" disabled={!!queued} title="Освободить оперативную память" onClick={() => q.reset()}>Выгрузить</Button>}
      </div>
      {(q.error || notice) && <div className="message" role="alert">{q.error || notice}</div>}
      <div className="privacy"><LockKeyhole />Аудио и текст остаются в браузере</div>
    </main>
    <footer><a href={repo + '/releases/latest'}>Скачать для компьютера <ArrowUpRight size={14} /></a>
      <a href={repo + '/tree/main/web'}>Исходный код</a></footer>
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
