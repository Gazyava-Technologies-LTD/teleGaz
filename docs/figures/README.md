# How to read the benchmarks

The first chart uses multilingual averages published by the TinyASR project. The second compares two TinyASR weight formats on the same Russian recordings in teleGaz. The scores come from different experiments.

## Download size and relative word error rate

[View the chart](size-error.svg) · [Download the table](size-error.csv) · [Explore the original benchmark](https://dkaraush.github.io/tinyasr/benchmark.html)

The chart uses the **Download Size** and **Average** rows of the [TinyASR comparison](https://github.com/dkaraush/tinyasr/blob/main/benchmark.svg). It covers 22 downloadable models and three cloud APIs. Each point's vertical position is its published mean word error rate (WER) divided by TinyASR's mean of 12.31%. A point at 0.5× has half the average WER. Points higher on the chart have lower error rates.

Both axes use logarithmic scales. Sizes use decimal MB and GB. Approximate sizes are marked in the CSV. Different language packs and weight formats can have different download sizes in teleGaz. APIs have no download size and share only the vertical scale. The table includes full model names, character error rates (CER) and benchmark counts.

**Coverage varies from 20 to 209 benchmarks per model.** A model evaluated on fewer languages may have faced a different mix of difficulty. The chart provides context for download sizes and reported results. For a direct comparison, select the same language and dataset for both models in the original benchmark. Inclusion in the chart does not imply support in teleGaz.

The source HTML snapshot has SHA-256 `0718176aed6dbc482a0a82f964fc0ecdea47aa4b7906b73d0e59ea559ea0ef2b`. The online table may change.

## INT4 and FP32 on the same CPU

[View the chart](benchmark.svg) · [Download the measurements](benchmark.csv) · [Benchmark code](../../src/bin/benchmark.rs) · [Scoring code](../../src/metrics.rs)

On the original clips, INT4 took **15.90 seconds** and FP32 took **23.78 seconds**. FP32 made 135 word errors and INT4 made 136. The difference in WER was −0.043 percentage points, with a 95% confidence interval from −0.772 to +0.650. This sample gives no clear evidence of an accuracy advantage for either format.

| Original audio | INT4 | FP32 |
| --- | ---: | ---: |
| Substitutions / deletions / insertions | 105 / 22 / 9 | 108 / 19 / 8 |
| Word error rate | 5.79% | 5.75% |
| Character error rate | 1.665% | 1.476% |
| Exact transcripts after normalization | 61 / 120 | 57 / 120 |
| Audio seconds processed per second | 86.8 | 58.1 |

### Audio and selection

We used the Russian test split of [Google FLEURS](https://huggingface.co/datasets/google/fleurs/tree/70bb2e84b976b7e960aa89f1c648e09c59f894dd/data/ru_ru) by [Conneau et al. (2022)](https://arxiv.org/abs/2205.12446), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). After sorting by WAV filename, we took the first 60 clips from each of the two gender labels and skipped repeated sentence IDs and normalized text. The labels describe recordings. The number of distinct speakers is unknown.

The 120 clips contain 1,380.36 seconds of read speech and 2,349 reference words. We converted the audio to mono 16 kHz PCM16. The Opus condition encodes and decodes the same clips at 16 kbps in VoIP mode. The noise condition adds deterministic noise at a target signal-to-noise ratio of +10 dB before clipping. These conditions reuse the same speech.

The CSV also includes 12 separate synthetic controls made with Piper's [Dmitri](https://huggingface.co/rhasspy/piper-voices/blob/main/ru/ru_RU/dmitri/medium/MODEL_CARD) and [Natasha](https://huggingface.co/rhasspy/piper-voices/blob/main/ru/ru_RU/natasha/medium/MODEL_CARD) voices. The bars show only the three conditions based on human speech.

### Timing and scoring

Each model ran in a separate process on Windows using a Ryzen 5 7500F, four CPU threads, Russian decoding and beam width four. Inference time sums the per-clip calls after warm-up and excludes file reading and model loading. Peak working set across the full run includes code, model and buffers. It reached 135.61 MiB for INT4 and 337.71 MiB for FP32. Performance varies with hardware and workload.

The scorer lowercases text, maps ё to е, splits on punctuation and keeps digits as written. WER divides the total number of word substitutions, deletions and insertions by the total number of reference words. CER uses characters without spaces. Insertions can push either rate above 100%.

Confidence intervals use 10,000 paired bootstrap resamples of clips. We recompute the corpus WER difference (FP32 minus INT4) for each resample and report the 2.5th and 97.5th percentiles. The paired interval appears in both rows for each condition in the CSV.


### Running the paired harness

The repository includes the [runner](../../src/bin/benchmark.rs) and [report generator](../../src/bin/report.rs). The full experiment needs a separate local corpus. Its fixed sample counts and profile are part of the test design. The HTML report describes the original hardware and corpus, so update those labels if you adapt it to another experiment.

| Under the experiment root | Required content |
| --- | --- |
| `models/` | Both en-ru-uk TZF files, `silero_vad.onnx` and `tinypar.tpar` |
| `bench/fleurs/` | 120 numbered original WAV files starting at `0001.wav` and a UTF-8 `manifest.jsonl` |
| `bench/opus/` | The Opus round trips using the same filenames |
| `bench/synth/` | 12 control WAV files and a separate `manifest.jsonl` |

Each manifest line contains a JSON object with `file`, `text` and `gender`. Use the original FLEURS gender labels for the two 60-recording subsets. WAV inputs are mono, 16 kHz, signed 16-bit PCM. The runner generates the noise condition in memory. Start with a new output directory name and run these commands from the experiment root after building the binaries.

```powershell
cargo build --release --locked --bins
.\target\release\benchmark.exe . .\run-01
.\target\release\report.exe .\run-01
```

Open `run-01/Benchmark.html` or inspect `run-01/Pairs.csv` for individual results. Both files include reference and hypothesis text. Keep them private when working with personal recordings.

## Soda 3D rendering

[Watch the 15-second run](https://gazyava-technologies-ltd.github.io/teleGaz/soda/) · [All measurements](soda-gpu.csv) · [Test code](../../src/soda/gpu/bench.rs)

The video was encoded at 60 fps. Its captions show the averages for four scenes from the 4× SSAA run. The CSV also includes the default fast mode, two more scenes and both output sizes. Each GPU mode has its own CPU reference run. Supersampling applies only to the GPU.

We used a Ryzen 5 7500F and a GeForce GTX 1660 SUPER with Vulkan on Windows x64. For each scene, the CPU and GPU renderers received the same sequence of simulation states. We warmed up each renderer for eight frames and measured the next 200. The timer starts before preparing geometry and stops when the packed BGRA frame reaches system memory. Initialization, simulation, window presentation and video encoding fall outside the timer.

- `fps` is 1,000 divided by the mean frame time in milliseconds. `p50_ms` and `p95_ms` are the median and 95th percentile frame times.
- `within_240_pct` is the share of frames that took at most 1,000 / 240 ms. The in-game **F3** counter measures frames received by the window separately.
- `mix` and `rotate` cover the glass. `serve` uses the automatic pour. `f5` moves the hand while pouring, `f5-orbit` also turns the camera and `f5-gulp` animates the final swallow.

To repeat both runs on a computer with a hardware adapter, start PowerShell at the repository root. The test saves sample timings and example frames to the two output directories. It needs no speech models.

```powershell
$env:TELEGAZ_GPU_FRAMES = "200"
foreach ($samples in 1, 4) {
    $env:TELEGAZ_GPU_SSAA = "$samples"
    $env:TELEGAZ_GPU_BENCH = Join-Path $PWD "results/soda-$samples"
    cargo test --release --locked --bin teleGaz soda::gpu::bench -- --ignored --nocapture --test-threads=1
}
```
