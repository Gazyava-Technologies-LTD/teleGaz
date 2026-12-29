![teleGaz — Speech to text with TinyASR on Windows, macOS and Linux](docs/figures/telegaz.svg)

<p align="center">
  <a href="https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/latest"><b>Download</b></a>&emsp; / &emsp;
  <a href="#build-and-run">Build</a>&emsp; / &emsp;
  <a href="#model-catalog">Model catalog</a>&emsp; / &emsp;
  <a href="#benchmarks">Benchmarks</a>&emsp; / &emsp;
  <a href="docs/RU.md">По-русски</a>
</p>

Drop a voice message into **teleGaz**, play a phrase from its timestamp and correct the transcript in place. Want to see whether full precision helps? Choose **A/B** to run both TinyASR models on the same samples. The editor highlights the words where they disagree.

The interface is in Russian. The desktop app uses Rust, GPUI and CPU inference. You choose the model downloads. Once installed, the speech engines process your recordings on your computer.

## Get started

[Download the latest release](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/latest). Choose the archive for your system and processor, then check it against `SHA256SUMS.txt`. Each release archive is portable and comes without model weights.

| System | Choose `x64` for | Choose `arm64` for | After extraction |
| --- | --- | --- | --- |
| Windows | Intel or AMD x64 PCs | Windows 11 on Arm | Run `teleGaz.exe` |
| macOS | Intel Macs | Macs with Apple silicon | Open `teleGaz.app` |
| Linux | `x86_64` | `aarch64` | Run `./teleGaz` |

Windows and macOS use ZIP archives. Linux uses `.tar.gz` archives. For example, on a Windows 11 PC with an AMD Ryzen processor, choose `teleGaz-1.1.0-Windows-x64.zip` for version 1.1.0.

On Windows and Linux, extract to a writable folder. The app keeps its data beside the executable. On macOS, data goes in `~/Library/Application Support/teleGaz`.

The Windows executables are unsigned. The macOS apps have ad hoc signatures and have not been notarized by Apple, so macOS may block the first launch. Both Linux builds target Ubuntu 24.04 with a graphical session, Vulkan, fontconfig and ALSA. Each Linux archive lists the linked libraries in `runtime-libraries.txt`.

1. On first launch, open **Модели** and start with **TinyASR INT4**. Click **Скачать** to see the source and download size. Click **Начать загрузку** to confirm.
2. Select the spoken language. Drop one file onto the window, press **Ctrl+O** to browse or **Ctrl+R** to record. Press **Ctrl+R** again to stop and transcribe.
3. Edit the result in **Текст**. Press **Ctrl+S** to save a text file. In **По времени**, click a segment to hear it or export the original timed segments as SRT. Edits to the plain text stay separate from the subtitles.

The data folder holds `models/` and `settings.json`. The default save dialog starts in `exports/`. Save recordings as WAV with **Ctrl+Shift+S**. Session history stays in memory. Upgrading a Windows or Linux setup? Close teleGaz, keep your data folder and replace the executable.

### Play while you wait

**Ctrl+G** opens 42 games, including a minefield, a gold mine and a snake. Spin **Газовый автомат** to unlock one of eight tools. For example, **Минута славы** estimates speaking time at three reading speeds. Preview on the transcript or try the built-in sample. Copy a result only when you want it. The arcade works without speech models or an internet connection.

[All 42 games and controls in Russian](docs/ARCADE.md) · [Start directly in the arcade](#build-and-run)

### Keyboard and themes

![Carbon, Graphite, Laguna, Orchid, Mint, Amber, Sakura and Midnight speaker icons](docs/figures/themes.svg)

Press **Ctrl+K** and type a theme name, or press **Ctrl+T** to show the eight themes. Use **↑ / ↓** to preview a theme, **Enter** to save it or **Esc** to go back. The speaker icon follows the window theme. The executable keeps its original icon in Explorer.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Search commands and themes |
| Ctrl+T | Show just the themes |
| Ctrl+Enter | Run again with the selected model and settings |
| Ctrl+H | Reopen a recording from this session |
| Ctrl+B | Show or hide settings, including in compact windows |
| Ctrl+G | Open the arcade |
| Ctrl+Shift+S | Save the current audio as WAV |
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

### What got faster in 1.1?

Repeat runs can reuse the most recent TinyASR recognizers. A/B mode splits the selected thread count between the two models when at least two threads are available. Choose **Ctrl+K → Выгрузить модели из памяти** to release the cache.

![Separate timing experiments on an AMD Ryzen 5 7500F](docs/figures/speed.svg)

The standalone experiments used different FLEURS subsets. The 14-clip reuse test and 12-clip scheduling test produced identical paired text and subtitles within each comparison. [Method and limitations](docs/PERFORMANCE.md) · [Raw timings](docs/figures/speed.csv)

### How much does full precision change?

On 120 Russian FLEURS recordings, INT4 transcribed **23 minutes of speech in 15.90 seconds**. FP32 took 23.78 seconds and made one fewer word error across 2,349 reference words. The paired 95% confidence interval includes zero, so this sample does not establish an accuracy winner.

![TinyASR benchmark comparing INT4 and FP32 on original audio, Opus and added noise](docs/figures/benchmark.svg)

Inference times exclude reading the audio and loading the models. The same Ryzen 5 7500F used four CPU threads and a beam width of four in both runs. [Measurements in CSV](docs/figures/benchmark.csv) / [Test design and scoring](docs/figures/README.md#int4-and-fp32-on-the-same-cpu)

### How small is TinyASR?

This separate chart uses the [upstream TinyASR comparison](https://dkaraush.github.io/tinyasr/benchmark.html). **Higher means lower word error rate.** Coverage varies from 20 to 209 benchmarks per model, so the averages reflect different mixes of languages and datasets. The catalog above lists the engines you can run in teleGaz.

![Download size and relative word error rate for 22 downloadable models and three APIs](docs/figures/size-error.svg)

[All 25 entries in CSV](docs/figures/size-error.csv) / [Axes, sources and limitations](docs/figures/README.md#download-size-and-relative-word-error-rate)

## Build and run

Install [Rust stable](https://rustup.rs/) and the native build tools for your platform. On Windows x64 or ARM64, use the MSVC Rust toolchain, the Visual Studio **Desktop development with C++** workload and a Windows SDK. On macOS, install the Xcode command line tools. On Linux, see the [Ubuntu packages in CI](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/main/.github/workflows/portable.yml).

```sh
git clone https://github.com/Gazyava-Technologies-LTD/teleGaz.git
cd teleGaz
cargo run --release --locked
# Optional shortcut to open the arcade
cargo run --release --locked -- --arcade
```

Cargo builds the desktop binary in `target/release/`. A standard checkout stores data at the project root. [Browse the full source](https://github.com/Gazyava-Technologies-LTD/teleGaz) for the code links below.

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
