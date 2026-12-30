# Credits and licenses

The teleGaz desktop app, Whisper adapter, [web app](web) and [WebAssembly adapter](web/engine) use [AGPL-3.0-only](LICENSE). The following projects retain their own licenses. Speech model weights and benchmark recordings are separate downloads.

## Code and design in this repository

| Project | Contribution | License |
| --- | --- | --- |
| [TinyASR](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84) | The Rust library, C headers, Cargo manifest, README and license in [vendor/tinyasr](vendor/tinyasr). The TinyPar test fixture path comes from `TINYASR_TEST_TPAR`. The local `wasm-f32` feature selects [SIMD128 with floating-point activations](vendor/tinyasr/src/kernels.rs) for the browser build while retaining INT4 weights. The default desktop kernel selection is unchanged. The desktop integration and FP32 repacker live in [src](src). | [Apache-2.0](vendor/tinyasr/LICENSE) |
| [GPUI 0.3.0](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/examples/input.rs) | [The transcript editor](src/editor.rs) adapts the input example by Zed Industries, Inc. (copyright 2022–2025) for multiline layout, text selection, keyboard commands and undo history. | [Apache-2.0](licenses/GPUI-Apache-2.0.txt) |
| [GazChess](https://github.com/Gazyava-Technologies-LTD/gazchess/blob/8adb9d7a784368ba0b8e7a214efe9a5cb378ceac/docs/rust-gpui/style-guide.md) | The settings and About screens, Carbon and Graphite palettes, panel geometry and command palette draw on the style guide and [design tokens](https://github.com/Gazyava-Technologies-LTD/gazchess/blob/8adb9d7a784368ba0b8e7a214efe9a5cb378ceac/docs/rust-gpui/tokens.json) by Gazyava Technologies LTD and GazChess contributors. | [AGPL-3.0-only](LICENSE) |

## Web interface

The [web manifest](web/package.json) lists the UI dependencies and [package-lock.json](web/package-lock.json) pins their versions. The site includes copies of the [TinyASR license](web/public/LICENSE-TinyASR.md), [shadcn/ui license](web/public/LICENSE-shadcn.md) and [Inter license](web/public/LICENSE-Inter.md). Vite generates [the web dependency notices](https://gazyava-technologies-ltd.github.io/teleGaz/licenses.md) in `web/dist/licenses.md` during the production build.

| Component | Use | License |
| --- | --- | --- |
| React, React DOM, Radix UI, clsx and tailwind-merge | Rendering, controls and styles | MIT |
| [shadcn/ui](https://ui.shadcn.com/) | Adapted button and select components | [MIT](web/public/LICENSE-shadcn.md) |
| class-variance-authority | Component variants | Apache-2.0 |
| Lucide React | Interface icons, including icons derived from Feather | ISC and MIT for Feather icons |
| Inter via Fontsource | Locally served Latin and Cyrillic font files | [OFL-1.1](web/public/LICENSE-Inter.md) |
| fflate | Browser ZIP exports | MIT |

## Models and optional software

The catalog uses pinned model revisions. [The download code](src/download.rs) identifies the files and providers for TinyASR and Whisper. The [GigaAM installer](src/gigaam.rs) runs separately on request.

- **Telegram TinyASR.** The [model card](https://huggingface.co/TelegramMessenger/TinyASR/blob/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/README.md) lists Apache-2.0 for the quantized packs and FP32 checkpoints. The FP32 conversion repacks the inference tensors and upstream dequantized end-of-utterance head into a TZF container. The card credits [ESPnet YODAS v3](https://huggingface.co/datasets/espnet/yodas3) for training data.
- **Silero VAD.** The [Silero Team](https://github.com/snakers4/silero-vad) provides the voice activity detector under the [MIT license](licenses/Silero-VAD-MIT.txt).
- **OpenAI Whisper.** The Hugging Face model cards for [Tiny](https://huggingface.co/openai/whisper-tiny) and [Base](https://huggingface.co/openai/whisper-base) list Apache-2.0. [OpenAI's original project](https://github.com/openai/whisper#license) lists MIT for its code and weights. The Rust adapter uses [Candle](https://github.com/huggingface/candle) and [Tokenizers](https://github.com/huggingface/tokenizers) from Hugging Face.
- **GigaAM.** The [GigaChat team's Python package](https://github.com/salute-developers/GigaAM/tree/323ca6982c2238f9a7dd728e769dce09e1bcb908) uses the [MIT license](https://github.com/salute-developers/GigaAM/blob/323ca6982c2238f9a7dd728e769dce09e1bcb908/LICENSE). The optional setup uses [uv](https://github.com/astral-sh/uv) to install a Python environment, [PyTorch](https://github.com/pytorch/pytorch), [TorchAudio](https://github.com/pytorch/audio) and the package's dependencies. [The adapter](src/gigaam.py) fetches the selected checkpoints and tokenizers from the SberDevices CDN.

## Benchmark sources

The model size and relative error figure uses the [TinyASR multilingual benchmark](https://dkaraush.github.io/tinyasr/benchmark.html). The paired INT4 and FP32 measurements come from a separate teleGaz run. See the [figure notes and data](docs/figures/) for the method and numerical results.

The paired run uses 120 samples from the [Russian FLEURS test split](https://huggingface.co/datasets/google/fleurs/tree/70bb2e84b976b7e960aa89f1c648e09c59f894dd/data/ru_ru) by Alexis Conneau and colleagues, Google, 2022 ([paper](https://arxiv.org/abs/2205.12446), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). The samples were converted to mono 16 kHz PCM16. Additional runs used Opus compression and added noise.

The synthetic checks used [Piper](https://github.com/OHF-Voice/piper1-gpl) and two Russian voices. [Dmitri](https://huggingface.co/rhasspy/piper-voices/blob/main/ru/ru_RU/dmitri/medium/MODEL_CARD) credits [OHF-Voice](https://github.com/OHF-Voice/voice-datasets). [Natasha](https://huggingface.co/rhasspy/piper-voices/blob/main/ru/ru_RU/natasha/medium/MODEL_CARD) credits [SOVA TTS](https://github.com/sovaai/sova-tts) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [FFmpeg](https://ffmpeg.org/) handled preprocessing.

## Rust dependencies

The [app manifest](Cargo.toml) and [adapter manifest](whisper/Cargo.toml) list the direct dependencies. [Cargo.lock](Cargo.lock) records the package versions for the desktop build. Each package includes its own license metadata.

| Direct dependencies | Declared license |
| --- | --- |
| gpui, gpui_platform, cpal, hound, tokenizers | Apache-2.0 |
| [Symphonia 0.5.5 and its codecs](https://github.com/pdeljanov/Symphonia/tree/6d533f26150953a882a6a111ebd13f0abf7129d5) | [MPL-2.0](licenses/MPL-2.0.txt) |
| ogg | [BSD-3-Clause](licenses/ogg-BSD-3-Clause.txt) |
| zip | MIT |
| embed-resource | [MIT](licenses/embed-resource-MIT.txt) |
| bytemuck, raw-window-handle | MIT or Apache-2.0 or Zlib |
| [image 0.25.10](https://github.com/image-rs/image), [semver 1.0.28](https://github.com/dtolnay/semver), [time 0.3.55](https://github.com/time-rs/time) | MIT or Apache-2.0 |
| wgpu, pollster | MIT or Apache-2.0 |
| candle-core, candle-nn, candle-transformers, flate2, hex, opus-decoder, resvg, serde, serde_json, sha1, sha2, tempfile, ureq, windows-sys | MIT or Apache-2.0 |

For the full dependency tree of a Windows build, run `cargo tree --locked --target x86_64-pc-windows-msvc` from the repository root.

## Soda 3D character geometry

The desktop game embeds `assets/guest.mesh`, an indexed head, neck and shoulder mesh derived from [MakeHuman hm08](https://github.com/makehumancommunity/makehuman/blob/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/3dobjs/base.obj) and its [facial expression targets](https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data/targets/expression/units/caucasian). These [MakeHuman core assets](https://static.makehumancommunity.org/about/license.html) are [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Credits include Manuel Bastioni, Data Collection AB, Joel Palmius and Jonas Hauquier. The neutral mesh was cropped, reindexed, triangulated and packed with mouth opening, eyelid closure and smile offsets. The game constructs the hair, eyes, teeth, clothing, glass, liquid and restaurant at runtime.
