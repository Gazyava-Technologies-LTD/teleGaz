import { useEffect, useRef, useState } from 'react'
import { Dialog } from 'radix-ui'
import {
  ArrowLeft, ArrowUpRight, ChevronRight, CircleAlert, CodeXml, Info,
  Languages, LoaderCircle, Moon, Palette, RefreshCw, Scale, Settings as Gear,
  Sun, Users, X, History,
} from 'lucide-react'
import { Button } from '@/components/ui/button'
import { version } from '../package.json'
import { labels, type Locale } from './locale'
import { desktopRelease, repo, type Release } from './releases'

type Preferences = {
  locale: Locale
  setLocale: (locale: Locale) => void
  dark: boolean
  setDark: (dark: boolean) => void
}

function UpdateCheck({ locale }: { locale: Locale }) {
  const t = labels[locale]
  const [result, setResult] = useState<Release>()
  const [pending, setPending] = useState(false)
  const request = useRef<AbortController | null>(null)

  // При возврате в настройки или закрытии окна прерываем незавершённый
  // запрос. Таймаут в открытом окне позволяет сразу повторить проверку.
  useEffect(() => () => {
    request.current?.abort()
    request.current = null
  }, [])

  async function check() {
    if (request.current) return
    const controller = new AbortController()
    request.current = controller
    const timer = window.setTimeout(() => controller.abort(), 10_000)
    setPending(true)
    setResult(undefined)
    try {
      const release = await desktopRelease(controller.signal)
      if (request.current === controller) setResult(release)
    } catch {
      if (request.current === controller) setResult({ state: 'checkFailed' })
    } finally {
      clearTimeout(timer)
      if (request.current === controller) {
        request.current = null
        setPending(false)
      }
    }
  }

  return <section className="update-section">
    <div className="settings-row">
      <strong>{t.desktopApp}</strong>
      <Button variant="outline" size="sm" onClick={check} disabled={pending} title={t.checkHint}>
        {pending ? <><LoaderCircle className="animate-spin" />{t.checking}</> : <><RefreshCw />{t.check}</>}
      </Button>
    </div>
    <div role="status" className="release-result">
      {result?.state === 'found' ? <a href={repo + '/releases/tag/' + result.tag} target="_blank" rel="noreferrer">
        {t.latest} · {result.tag} <ArrowUpRight />
      </a> : result && t[result.state]}
    </div>
  </section>
}

function About({ locale }: { locale: Locale }) {
  const t = labels[locale]
  const links = [
    { label: t.source, href: repo + '/tree/main/web', icon: CodeXml },
    { label: t.history, href: repo + '/releases', icon: History },
    { label: t.report, href: repo + '/issues/new', icon: CircleAlert },
    { label: t.contributors, href: repo + '/graphs/contributors', icon: Users },
    { label: t.licenses, href: repo + '/blob/main/THIRD_PARTY.md', icon: Scale },
  ]

  return <>
    <div className="about-logo">
      <img src={import.meta.env.BASE_URL + 'speaker.svg'} alt="" />
      <div><strong>teleGaz Web</strong><small>{t.version} {version}</small></div>
    </div>
    <Dialog.Description className="about-summary">{t.aboutText}</Dialog.Description>
    <UpdateCheck locale={locale} />
    <div className="about-links">
      {links.map(({ label, href, icon: Icon }) => <a key={href} href={href} target="_blank" rel="noreferrer">
        <Icon />{label}<ArrowUpRight />
      </a>)}
    </div>
    <div className="credits">
      © {new Date().getFullYear()} Gazyava Technologies LTD · <a href={repo + '/blob/main/LICENSE'} target="_blank" rel="noreferrer">AGPL-3.0-only</a>
      <div lang="en">GAZYAVA FOREVER</div>
    </div>
  </>
}

// Независимый диалог оставляет редактор и Recorder смонтированными.
// Radix удерживает фокус внутри окна и возвращает его кнопке в шапке.
export function Settings({ locale, setLocale, dark, setDark }: Preferences) {
  const t = labels[locale]
  const [about, setAbout] = useState(false)
  const back = useRef<HTMLButtonElement>(null)
  const details = useRef<HTMLButtonElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (panel.current) panel.current.scrollTop = 0
    const target = about ? back.current : details.current
    target?.focus({ preventScroll: true })
  }, [about])

  return <Dialog.Root onOpenChange={open => { if (!open) setAbout(false) }}>
    <Dialog.Trigger asChild>
      <Button size="icon-sm" variant="ghost" aria-label={t.settings} title={t.settings}><Gear /></Button>
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Overlay className="settings-overlay" />
      <Dialog.Content className="settings-panel" ref={panel} onEscapeKeyDown={event => {
        if (about) {
          event.preventDefault()
          setAbout(false)
        }
      }}>
        <div className="settings-heading">
          {about && <Button variant="ghost" size="icon-sm" aria-label={t.back} title={t.back} ref={back}
            onClick={() => setAbout(false)}><ArrowLeft /></Button>}
          <Dialog.Title>{about ? t.about : t.settings}</Dialog.Title>
          <Dialog.Close asChild>
            <Button size="icon-sm" variant="ghost" aria-label={t.close} title={t.close}><X /></Button>
          </Dialog.Close>
        </div>
        {about ? <About locale={locale} /> : <>
          <div className="settings-row">
            <strong><Languages />{t.uiLanguage}</strong>
            <div className="choice" role="group" aria-label={t.uiLanguage}>
              <button lang="ru" aria-pressed={locale === 'ru'} onClick={() => setLocale('ru')}>Русский</button>
              <button lang="en" aria-pressed={locale === 'en'} onClick={() => setLocale('en')}>English</button>
            </div>
          </div>
          <Dialog.Description className="settings-hint">{t.languageHint}</Dialog.Description>
          <div className="settings-row theme-row">
            <strong><Palette />{t.theme}</strong>
            <div className="choice" role="group" aria-label={t.theme}>
              <button aria-pressed={!dark} onClick={() => setDark(false)}><Sun />{t.light}</button>
              <button aria-pressed={dark} onClick={() => setDark(true)}><Moon />{t.dark}</button>
            </div>
          </div>
          <button ref={details} className="settings-row about-button" onClick={() => setAbout(true)}>
            <strong><Info />{t.about}</strong><ChevronRight />
          </button>
        </>}
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>
}
