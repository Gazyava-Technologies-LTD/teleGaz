![teleGaz — Speech to text with TinyASR on Windows](docs/figures/telegaz.svg)

<p align="center">
  <a href="#build-and-run"><b>Build and run</b></a>&emsp; / &emsp;
  <a href="#model-catalog">Model catalog</a>&emsp; / &emsp;
  <a href="#benchmarks">Benchmarks</a>&emsp; / &emsp;
  <a href="docs/RU.md">По-русски</a>
</p>

Drop a voice message into **teleGaz**, play a phrase from its timestamp and correct the transcript in place. Want to see whether full precision helps? Choose **A/B** to run both TinyASR models on the same samples. The editor highlights the words where they disagree.

The interface is in Russian. The Windows app uses Rust, GPUI and CPU inference. You choose the model downloads. Once installed, the speech engines process your recordings on your computer.

## Build and run

Use 64-bit Windows, [Rust stable with the MSVC toolchain](https://rustup.rs/), the Visual Studio **Desktop development with C++** workload and a Windows SDK. The first Cargo build downloads Rust dependencies and compiles GPUI and Candle.

```powershell
gh repo clone Gazyava-Technologies-LTD/teleGaz
Set-Location teleGaz
cargo run --release --locked
```

1. On first launch, open **Модели** and start with **TinyASR INT4**. Click **Скачать** to see the source and download size. Click **Начать загрузку** to confirm.
2. Select the spoken language. Drop one file onto the window, press **Ctrl+O** to browse or **Ctrl+R** to record. Press **Ctrl+R** again to stop and transcribe.
3. Edit the result in **Текст**. Press **Ctrl+S** to save a text file. In **По времени**, click a segment to hear it or export the original timed segments as SRT. Edits to the plain text stay separate from the subtitles.

The built program is `target\release\teleGaz.exe`. From a standard Cargo checkout it stores `models\` and `settings.json` at the project root. For a portable copy, move the executable to a writable folder and copy `models\` there to reuse your downloads. Audio and the session history stay in memory until you close the app. Save your edits first.

### Keyboard and themes

![Carbon, Graphite, Laguna, Orchid, Mint, Amber, Sakura and Midnight speaker icons](docs/figures/themes.svg)

Press **Ctrl+K** and type a theme name, or press **Ctrl+T** to show the eight themes. Use **↑ / ↓** to preview a theme, **Enter** to save it or **Esc** to go back. The speaker icon follows the window theme. The executable keeps its original icon in Explorer.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Search commands and themes |
| Ctrl+T | Show just the themes |
| Ctrl+Enter | Run again with the selected model and settings |
| Ctrl+H | Reopen a recording from this session |
| Ctrl+B | Toggle the settings panel in a wide window |
| Esc | Close the palette or request cancellation of a running job |

Supported inputs include Ogg Opus voice messages, WAV, FLAC, MP3, Vorbis and compatible AAC tracks in M4A or MP4. The decoder converts audio to 16 kHz mono. Support depends on the codec inside the file.

## Model catalog

| Model | First download | Runtime |
| --- | ---: | --- |
| TinyASR INT4, English / Russian / Ukrainian | 36.1 MB | Rust, CPU |
| TinyASR FP32, same three languages | 302.0 MB from scratch, 265.9 MB after INT4 | Rust, CPU |
| Six more TinyASR packs | Approx. 32–38 MB each, plus shared files | Rust, CPU |
| Whisper Tiny / Base | 153.5 / 292.9 MB | Rust, Candle CPU |
| GigaAM v4 RNNT / v3 E2E RNNT | 486.4 / 449.2 MB plus Python dependencies | Python, PyTorch CPU |

**TinyASR.** The extra packs cover French, German, English, Spanish, Italian, Portuguese, Kazakh, Kyrgyz, Belarusian, Chinese, Polish, Czech and Slovak. Choose Hugging Face or GitHub for the quantized packs. The FP32 installer uses [Telegram's checkpoint](https://huggingface.co/TelegramMessenger/TinyASR) and the INT4 container layout. It keeps the full-precision recognition tensors, adds the published dequantized end-of-utterance head and skips training-only projections. Allow at least 600 MB of free space for conversion. See [the repacker](src/fp32.rs).

**Optional engines.** Whisper uses the multilingual checkpoints. GigaAM requires [uv](https://docs.astral.sh/uv/) on PATH and installs an isolated Python 3.12 environment under `models\` after confirmation. The adapters are experimental. Offline tests cover their preprocessing and integration, while the paired end-to-end benchmark below covers TinyASR. No model weights, voice recordings or Python environment ship in this repository.

## Benchmarks

### How much does full precision change?

On 120 Russian FLEURS recordings, INT4 transcribed **23 minutes of speech in 15.90 seconds**. FP32 took 23.78 seconds and made one fewer word error across 2,349 reference words. The paired 95% confidence interval includes zero, so this sample does not establish an accuracy winner.

![TinyASR benchmark comparing INT4 and FP32 on original audio, Opus and added noise](docs/figures/benchmark.svg)

Inference times exclude reading the audio and loading the models. The same Ryzen 5 7500F used four CPU threads and a beam width of four in both runs. [Measurements in CSV](docs/figures/benchmark.csv) / [Test design and scoring](docs/figures/README.md#int4-and-fp32-on-the-same-cpu)

### How small is TinyASR?

This separate chart uses the [upstream TinyASR comparison](https://dkaraush.github.io/tinyasr/benchmark.html). **Higher means lower word error rate.** Coverage varies from 20 to 209 benchmarks per model, so the averages reflect different mixes of languages and datasets. The catalog above lists the engines you can run in teleGaz.

![Download size and relative word error rate for 22 downloadable models and three APIs](docs/figures/size-error.svg)

[All 25 entries in CSV](docs/figures/size-error.csv) / [Axes, sources and limitations](docs/figures/README.md#download-size-and-relative-word-error-rate)

## Inside the project

Follow a dropped file from [the window](src/app.rs) through [audio decoding](src/audio.rs) and [the worker](src/worker.rs) to [TinyASR](src/engine.rs). The two passes share one decoded buffer. [Word alignment](src/diff.rs) maps differences back to UTF-8 ranges for highlighting. The [theme table](src/themes.rs) drives the UI and the Windows icon resources built from [one SVG](assets/teleGaz.svg).

```powershell
cargo test --release --locked --bins
cargo test --release --locked --manifest-path whisper/Cargo.toml --lib
```

The default tests use no model downloads. See the [Russian walkthrough and local integration test](docs/RU.md) and [benchmark harness](docs/figures/README.md).

## Credits

An independent [Gazyava Technologies LTD.](https://github.com/Gazyava-Technologies-LTD) project built around [TinyASR](https://github.com/dkaraush/tinyasr), with a desktop design inspired by [GazChess](https://github.com/Gazyava-Technologies-LTD/gazchess).

[AGPL-3.0-only](LICENSE) / [Credits and third-party licenses](THIRD_PARTY.md)
