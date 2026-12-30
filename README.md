![teleGaz — Speech to text with TinyASR on Windows, macOS and Linux](docs/figures/telegaz.svg)

<p align="center">
  <a href="https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/latest"><b>Download</b></a>&emsp; / &emsp;
  <a href="https://gazyava-technologies-ltd.github.io/teleGaz/"><b>Open Web</b></a>&emsp; / &emsp;
  <a href="#batch-transcription">Batch transcription</a>&emsp; / &emsp;
  <a href="#soda-3d">Soda 3D</a>&emsp; / &emsp;
  <a href="#build-and-run">Build</a>&emsp; / &emsp;
  <a href="#model-catalog">Model catalog</a>&emsp; / &emsp;
  <a href="#benchmarks">Benchmarks</a>&emsp; / &emsp;
  <a href="docs/RU.md">По-русски</a>
</p>

Drop 20 recordings into **teleGaz**. Each opens in its own tab. Correct the first transcript while the next file runs, then save one text file per recording or collect them in a single ZIP.

Click a timestamp to replay a phrase. To compare TinyASR INT4 and FP32 on the same audio, choose **A/B**. The comparison view highlights words where the models disagree.

**New in 1.4.0** · [Soda 3D](#soda-3d) now runs on the GPU. [Watch the 15-second benchmark](https://gazyava-technologies-ltd.github.io/teleGaz/soda/) or press **Ctrl+Shift+G** on desktop to mix a drink while your recordings transcribe.

The desktop app uses Rust, GPUI and CPU inference. You choose which models to download. Once installed, the speech engines process recordings on your computer.

**[Try teleGaz Web](https://gazyava-technologies-ltd.github.io/teleGaz/)** for Russian, English or Ukrainian speech. Open the gear menu and select **English**, then click **Download model** to fetch TinyASR INT4 (about 36 MB). Drop audio files or record with your microphone. Edit the transcripts and download a TXT or a ZIP. A Rust WebAssembly worker processes the audio in your browser. [Source, privacy and setup](web/README.md).

## Get started

[Download the latest release](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/latest). Choose the archive for your system and processor, then check it against [SHA256SUMS.txt](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/SHA256SUMS.txt). Each release archive is portable and comes without model weights.

| System | Choose `x64` for | Choose `arm64` for | After extraction |
| --- | --- | --- | --- |
| Windows | [Intel or AMD x64 PCs](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Windows-x64.zip) | [Windows 11 on Arm](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Windows-arm64.zip) | Run `teleGaz.exe` |
| macOS | [Intel Macs](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-macOS-x64.zip) | [Macs with Apple silicon](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-macOS-arm64.zip) | Open `teleGaz.app` |
| Linux | [`x86_64`](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Linux-x64.tar.gz) | [`aarch64`](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Linux-arm64.tar.gz) | Run `./teleGaz` |

Windows and macOS use ZIP archives. Linux uses `.tar.gz` archives. The table links to the six portable builds of **teleGaz 1.4.0**.

On Windows and Linux, extract to a writable folder. The app keeps its data beside the executable. On macOS, data goes in `~/Library/Application Support/teleGaz`.

The Windows executables are unsigned. The macOS apps have ad hoc signatures and have not been notarized by Apple, so macOS may block the first launch. Both Linux builds target Ubuntu 24.04 with a graphical session, Vulkan, fontconfig and ALSA. Each Linux archive lists the linked libraries in `runtime-libraries.txt`.

1. The default interface language is Russian. Press **Ctrl+,** and choose **English**. Open **Models** and select **TinyASR INT4**. Click **Download** to see the source and size, then **Start download**.
2. Select the spoken language. Drop files onto the window, press **Ctrl+O** to select several recordings or **Ctrl+R** to record. Press **Ctrl+R** again to stop and transcribe.
3. Edit the result in **Text**. Press **Ctrl+S** to save a text file. In **Timeline**, click a segment to hear it or export the original timed segments as SRT. Edits to the plain text stay separate from the subtitles.

The data folder holds `models/` and `settings.json`. The single-file save dialog starts in `exports/`. Save recordings as WAV with **Ctrl+Shift+S**. Session history stays in memory. Upgrading a Windows or Linux setup? Close teleGaz, keep your data folder and replace the executable.

### Settings and updates

Press **Ctrl+,** on desktop or click the gear in the web header to change the interface language. The desktop app saves preferences in `settings.json`. Web preferences stay in your browser. Choose the spoken language separately before you add recordings.

Press **F1** on desktop or open **Settings → About** on the web. **Check for updates** asks the public GitHub API for the latest stable desktop release. You choose whether to open the release page and download an archive. The check sends no recordings or transcripts and installs nothing.

## Batch transcription

1. Choose the model and spoken language, then drop your recordings together. Files run in order. **Ctrl+H** shows the whole queue, including errors and files still waiting.
2. Choose an export below. You can pick the destination while transcription is running. teleGaz waits for the requested tabs to finish and saves the text as edited at that point.
3. Keep the window open until the status bar confirms the export. If a recording fails, open its tab and click **Retry** to retry. Other files keep moving through the queue.

| What to save | Control | Output |
| --- | --- | --- |
| Current transcript | **TXT** · Ctrl+S | One editable text file |
| Open tabs | **All TXT** · Ctrl+Shift+E | One UTF-8 TXT per recording in a folder you choose |
| Open tabs in one archive | **ZIP** · Ctrl+Alt+E | The same TXT files in a single ZIP |

**Names and contents.** Both `interview.wav` and `interview.ogg` can be in the same batch. Their transcripts become `interview.txt` and `interview (2).txt`. Folder export also skips names already in use. Replacing an existing ZIP requires confirmation. The archive contains only text files.

**Which tabs count?** Batch export includes the tabs open when you request it. Files added later belong to a future export. Closed and failed tabs are skipped. A successful recording with no detected speech produces an empty TXT. In **A/B**, choose the transcript for each tab in **Compare**. The selected version is marked **Selected for TXT**.

**Pause** lets the current recording finish before stopping the queue. **Resume** resumes it. **Cancel** beside a scheduled export cancels the export and leaves transcription running. The app writes transcripts only when you request a save.

### Play while you wait

**Ctrl+G** opens 42 games, including a minefield, a gold mine and a snake. Spin **Gas Slots** to unlock one of eight tools. For example, **Minute of Fame** estimates speaking time at three reading speeds. Preview on the transcript or try the built-in sample. Copy a result only when you want it. The arcade works without speech models or an internet connection.

[All 42 games and controls in Russian](docs/ARCADE.md) · [Start directly in the arcade](#build-and-run)

### Soda 3D

[![Watch the Soda 3D benchmark. Mix a drink, serve a guest and switch to the F5 close-up.](https://raw.githubusercontent.com/Gazyava-Technologies-LTD/teleGaz/main/web/public/soda/soda-preview-1.4.0.gif)](https://gazyava-technologies-ltd.github.io/teleGaz/soda/)

**[Play the benchmark video](https://gazyava-technologies-ltd.github.io/teleGaz/soda/)** · [MP4 at 60 fps](https://gazyava-technologies-ltd.github.io/teleGaz/soda/Soda-GPU-1.4.0.mp4) · [Measurements](docs/figures/soda-gpu.csv) · [Reproduce the test](docs/figures/README.md#soda-3d-rendering)

| Scene in the video | CPU fps | GPU fps with 4× SSAA | GPU frame time, p95 |
| --- | ---: | ---: | ---: |
| Orbit the glass | 118.8 | 442.5 | 3.11 ms |
| Mix a drink | 314.1 | 528.8 | 2.39 ms |
| Serve automatically | 139.0 | 388.3 | 3.26 ms |
| Orbit in F5 close-up | 39.2 | 250.9 | 4.99 ms |

These are **offscreen** averages over 200 frames per scene on a GTX 1660 SUPER using Vulkan on Windows x64, with 1108 × 624 output. The timer includes GPU readback. The game window delivered **144 fps** while mixing with 4× SSAA on the test display. In the F5 orbit, 74.5% of supersampled frames took at most 4.17 ms. The default faster mode reached 327 fps offscreen and met that target in 96.5% of frames.

Click the cup in the desktop header, open **Soda 3D** from the arcade or press **Ctrl+Shift+G**. This separate GPUI game has a 360 ml glass and three shelves with **42 drinks, 42 syrups and 42 toppings**.

Try ginger ale, mint syrup and a lime wheel in free play. For a challenge, switch to orders. Each ticket asks for two drinks, a syrup and a topping. Match all four amounts without extras to earn five stars. Consecutive perfect orders earn bonus points.

| Control | Action |
| --- | --- |
| 1 / 2 / 3 | Switch between drinks, syrups and toppings |
| Hold the left mouse button in the glass | Stir in circles, shake with quick strokes or pull sideways to tip the cup |
| Drag with the right mouse button | Look around the restaurant |
| F3 / F4 | Show GPU or CPU and the delivered frame rate / toggle the wide restaurant view |
| Space | Stir the drink |
| Enter | Serve once pouring finishes |
| F5 | Pour by hand in close-up. Aim at the mouth, hold the left mouse button to pour and release to pause. Enter finishes automatically. |
| F6 | Toggle 4× supersampling on the GPU. It smooths the glass rim and the stream. Press F3 to hide the meter. |
| Backspace / Ctrl+Z | Undo the last ingredient |
| Esc | Close the game window |

In orders, missing more than 15% of a manual pour reduces the maximum rating. Keep pouring past **360 ml** and the excess runs down the glass onto the floor. The recipe and score reflect what remains. **Clear** also cleans up the puddle. On **Serve**, drag to orbit the customer as the cup empties. The game follows the display refresh rate. F3 counts new frames received by the game window.

The [wgpu renderer](src/soda/gpu.rs) starts when you open Soda 3D. It draws the restaurant, glass, liquid, toppings and guests on the GPU. In close-up, the head and its depth buffer stay in video memory until the camera or pose changes. The CPU simulates the drink, prepares geometry and passes the finished frame to GPUI. Speech recognition still runs on the CPU.

The default mode prioritizes speed. **F6** renders the scene at twice the width and height, then averages four samples per pixel on the GPU. If hardware acceleration is unavailable or the device stops responding, the game switches to its software renderer. Set `TELEGAZ_SODA_RENDERER=cpu` before launch to use it directly. See the [benchmark instructions](src/soda/gpu/bench.rs) for timing both renderers, including the readback to system memory.

Your favorite recipe, glass preference and scores are saved in `soda.json` in the data folder. The [ingredient list](src/soda/stock.rs), [liquid and floating toppings](src/soda/sim.rs) and [3D renderer](src/soda/render.rs) run entirely on desktop. The browser edition focuses on transcription.

### Keyboard and themes

![Carbon, Graphite, Laguna, Orchid, Mint, Amber, Sakura and Midnight speaker icons](docs/figures/themes.svg)

Press **Ctrl+K** and type a theme name, or press **Ctrl+T** to show the eight themes. Use **↑ / ↓** to preview a theme, **Enter** to save it or **Esc** to go back. The speaker icon follows the window theme. The executable keeps its original icon in Explorer.

| Shortcut | Action |
| --- | --- |
| Ctrl+O | Add one or more files |
| Ctrl+Tab / Ctrl+Shift+Tab | Switch to the next / previous recording |
| Ctrl+W | Close the current audio tab |
| Ctrl+H | Open the file list and queue |
| Ctrl+K | Search commands and themes |
| Ctrl+T | Show just the themes |
| Ctrl+Enter | Run again with the selected model and settings |
| Ctrl+B | Show or hide the speech controls |
| Ctrl+, | Open Settings |
| F1 | Open About |
| Ctrl+G | Open the arcade |
| Ctrl+Shift+G | Open Soda 3D |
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

Repeat runs can reuse the most recent TinyASR recognizers. A/B mode splits the selected thread count between the two models when at least two threads are available. Choose **Ctrl+K → Unload models from memory** to release the cache.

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

To build the [web edition](web/README.md) with Node.js 24 or later, continue from the repository root.

```sh
rustup target add wasm32-unknown-unknown
cd web
npm ci
npm test
npm run engine
npm run build -- --base /teleGaz/
cd ..
```

The static site is in `web/dist/`. GitHub Pages serves it under `/teleGaz/`. The [Rust adapter](web/engine/README.md) uses INT4 weights with SIMD128 and floating-point activations.

Cargo builds the desktop binary in `target/release/`. A standard checkout stores data at the project root. [Browse the full source](https://github.com/Gazyava-Technologies-LTD/teleGaz) for the code links below.

## Inside the project

[Desktop settings](src/app/settings.rs) and [browser settings](web/src/Settings.tsx) both offer manual checks for stable desktop releases.

Follow a dropped file from [the window](src/app.rs) through [the queue](src/app/batch.rs), [audio decoding](src/audio.rs) and [the worker](src/worker.rs) to [TinyASR](src/engine.rs). [File tabs](src/app/file_tabs.rs) keep the active recording in view. [Export scheduling](src/app/export_ui.rs) tracks the requested tabs and [batch export](src/batch_export.rs) creates the TXT files or ZIP. The two passes share one decoded buffer. [Word alignment](src/diff.rs) maps differences back to UTF-8 ranges for highlighting. The [theme table](src/themes.rs) drives the UI and the Windows icon resources built from [one SVG](assets/teleGaz.svg).

```powershell
cargo test --release --locked --bins
cargo test --release --locked --manifest-path whisper/Cargo.toml --lib
```

The default tests use no model downloads. See the [Russian walkthrough and local integration test](docs/RU.md) and [benchmark harness](docs/figures/README.md).

## Credits

An independent [Gazyava Technologies LTD.](https://github.com/Gazyava-Technologies-LTD) project built around [TinyASR](https://github.com/dkaraush/tinyasr), with a desktop design inspired by [GazChess](https://github.com/Gazyava-Technologies-LTD/gazchess).

[AGPL-3.0-only](LICENSE) / [Credits and third-party licenses](THIRD_PARTY.md)
