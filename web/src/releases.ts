const project = 'Gazyava-Technologies-LTD/teleGaz'
export const repo = 'https://github.com/' + project
const latest = 'https://api.github.com/repos/' + project + '/releases/latest'

export type Release =
  | { state: 'found'; tag: string }
  | { state: 'noReleases' | 'limited' | 'checkFailed' }

// Сайт не может определить установленную на компьютере версию. Показываем
// последнюю стабильную сборку desktop отдельно от номера версии самого сайта.
// Только явное нажатие кнопки вызывает этот запрос, в нём нет данных очереди.
export async function desktopRelease(signal: AbortSignal): Promise<Release> {
  const response = await fetch(latest, {
    signal, credentials: 'omit', referrerPolicy: 'no-referrer', redirect: 'error',
    cache: 'no-store', headers: { Accept: 'application/vnd.github+json' },
  })
  if (response.status === 404) return { state: 'noReleases' }
  if (response.status === 429 || (response.status === 403 && response.headers.get('x-ratelimit-remaining') === '0')) {
    return { state: 'limited' }
  }
  if (!response.ok) return { state: 'checkFailed' }
  const release = await response.json()
  // Строим ссылку внутри своего репозитория, игнорируя любые URL в ответе.
  const tag = release?.tag_name
  if (typeof tag !== 'string' || !/^v?\d+\.\d+\.\d+$/.test(tag) || release.draft || release.prerelease) {
    return { state: 'checkFailed' }
  }
  return { state: 'found', tag }
}
