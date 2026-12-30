import assert from 'node:assert/strict'
import { test } from 'node:test'
import { unzipSync, strFromU8 } from 'fflate'
import { decodeAudio, makeZip } from './src/audio.ts'
import { importModels, loadModels } from './src/models.ts'
import { describe, problemOf } from './src/errors.ts'
import { labels, savedLocale } from './src/locale.ts'
import { desktopRelease } from './src/releases.ts'

test('Язык страницы не влияет на язык записи и на обработку ошибки', async () => {
  assert.equal(savedLocale(), 'ru')
  assert.equal(labels.ru.speech.uk, 'Українська')
  assert.equal(labels.en.speech.uk, 'Ukrainian')
  assert.equal(labels.en.words(1), '1 word')
  assert.equal(labels.en.words(3), '3 words')
  const failure = await importModels([]).catch(error => problemOf(error, 'readModel'))
  assert.equal(describe(failure, 'ru'), 'Выберите один файл en-ru-uk.tzf.')
  assert.equal(describe(failure, 'en'), 'Select exactly one en-ru-uk.tzf file.')
  const unknown = problemOf(new Error('private data'), 'decode')
  assert.doesNotMatch(describe(unknown, 'en'), /private data/)
  const files = unzipSync(makeZip([{name:'.wav', text:'demo'}], labels.en.recording))
  assert.deepEqual(Object.keys(files), ['Recording.txt'])
})

test('Проверка релиза запрашивает только GitHub и принимает стабильную версию', async t => {
  const signal = new AbortController().signal
  const replies = [
    Response.json({ tag_name:'v1.2.3', html_url:'https://test.invalid/' }),
    Response.json({ tag_name:'v1.2.3', prerelease:true }),
    Response.json({ tag_name:'../x' }),
    new Response(null, {status:404}),
    new Response(null, {status:429}),
    new Response(null, {status:503}),
  ]
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    assert.equal(url, 'https://api.github.com/repos/Gazyava-Technologies-LTD/teleGaz/releases/latest')
    assert.equal(options.credentials, 'omit')
    assert.equal(options.referrerPolicy, 'no-referrer')
    assert.equal(options.redirect, 'error')
    assert.equal(options.body, undefined)
    assert.equal(options.signal, signal)
    return replies.shift()
  })
  assert.deepEqual(await desktopRelease(signal), {state:'found',tag:'v1.2.3'})
  for (const state of ['checkFailed', 'checkFailed', 'noReleases', 'limited', 'checkFailed']) {
    assert.deepEqual(await desktopRelease(signal), {state})
  }
})

test('UTF-8, редакторские правки, пустая речь и совпадающие имена файлов', () => {
  const samples = [
    { name: 'Проба.wav', text: 'Моя правка\nВторая строка' },
    { name: 'проба (2).m4a', text: '' },
    { name: 'Проба.mp3', text: 'Привіт' },
    { name: 'слой.opus', text: 'Раз' },
    { name: 'слой.flac', text: 'Два' },
  ]
  const files = unzipSync(makeZip(samples))
  assert.deepEqual(Object.keys(files), ['Проба.txt', 'проба (2).txt', 'Проба (3).txt', 'слой.txt', 'слой (2).txt'])
  assert.deepEqual(Object.values(files).map(b => strFromU8(b)), samples.map(s => s.text))
})

test('ZIP содержит только файлы в корне с допустимыми именами', () => {
  const samples = ['../имя.wav', 'C:\\dir\\CON.part.mp3', '.wav', 'а'.repeat(240) + '.ogg']
  const files = unzipSync(makeZip(samples.map(name => ({ name, text: name }))))
  assert.deepEqual(Object.keys(files), ['имя.txt', '_CON.part.txt', 'Запись.txt', 'а'.repeat(110) + '.txt'])
  assert.throws(() => makeZip([]))
})

test('Пустой файл и неполная модель не приводят к загрузке из сети', async () => {
  await assert.rejects(decodeAudio(new File([], 'empty.wav')), /нет звука/)
  await assert.rejects(importModels([]), /en-ru-uk.tzf/)
  await assert.rejects(importModels([new File([], 'en-ru-uk.tzf')]), /размер/)
  await assert.rejects(loadModels(() => assert.fail('Unexpected progress'), AbortSignal.abort()), {name:'AbortError'})
})

test('WAV PCM16 16 kHz сохраняет отсчёты точно, включая оба предела i16', async () => {
  const raw = Buffer.alloc(60)
  raw.write('RIFF')
  raw.writeUInt32LE(52, 4)
  raw.write('WAVEfmt ', 8)
  raw.writeUInt32LE(16, 16)
  raw.writeUInt16LE(1, 20)
  raw.writeUInt16LE(1, 22)
  raw.writeUInt32LE(16000, 24)
  raw.writeUInt32LE(32000, 28)
  raw.writeUInt16LE(2, 32)
  raw.writeUInt16LE(16, 34)
  raw.write('JUNK', 36)
  raw.writeUInt32LE(1, 40)
  raw.write('data', 46)
  raw.writeUInt32LE(6, 50)
  raw.writeInt16LE(-32768, 54)
  raw.writeInt16LE(1, 56)
  raw.writeInt16LE(32767, 58)
  const pcm = await decodeAudio(new File([raw], 'test.wav'))
  assert.deepEqual([...pcm], [-1, 1/32768, 32767/32768])
})
