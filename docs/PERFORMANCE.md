# TinyASR A/B prototype on a Ryzen 5 7500F

Two changes reduced elapsed time in a standalone Rust test of the INT4 and FP32 recognition path. Reusing loaded recognizers cut the measured time by **37.4%** on 14 clips. Running both recognizers together with two threads each cut it by **26.8%** on a separate 12-clip test.

![Two timing comparisons for paired TinyASR recognition](figures/speed.svg)

[Download the aggregate timings](figures/speed.csv) · [See the separate 120-clip accuracy benchmark](figures/README.md)

## Measurement scope

The test used Windows, an AMD Ryzen 5 7500F, release libraries, Russian FLEURS recordings in manifest order, and beam width 4. Each clip went through the English/Russian/Ukrainian TinyASR models in both INT4 and FP32, with Silero VAD and TinyPar. The harness decoded each WAV once and checked the mono 16 kHz samples against the PCM16 input before starting the recognition timers.

These timings cover the recognition calls and the setup and teardown indicated below. They exclude audio decoding, waveform generation, transcript comparison, SRT serialization, GPUI rendering and user interaction. They describe a prototype on one machine. The two comparisons use different subsets and timer boundaries, so their percentage reductions cannot be added or used to predict desktop latency.

## Reopening versus reusing recognizers

The first 14 clips contain 175.08 seconds of audio. Each model used four threads. The table sums the timed stages of 28 individual recognitions.

| Stage | Reopen for each clip | Reuse after warm-up |
| --- | ---: | ---: |
| Open recognizer | 3.968 s | Outside timer |
| Recognize | 6.012 s | 6.350 s |
| Release recognizer | 0.157 s | Outside timer |
| **Timed total** | **10.137 s** | **6.350 s** |

The reopen pass alternated which model ran first on each clip. Each call created a fresh recognizer, ran it and dropped it. The operating system's file cache was left intact. Here, “cold” refers only to the lifetime of the recognizer.

For the reuse comparison, each model ran in a separate series. The harness opened it once, warmed it up on the first clip, then timed recognition of the same first 14 clips from the longer series. Initial loading, warm-up and final release fall outside this steady-state total. The first request still incurs startup costs.

Opening and releasing models accounted for **40.7%** of the reopen total. Recognition itself took 0.339 s longer in the reuse series. The observed difference between totals was **3.787 s**, or **37.4%**. Each variant ran once, in different orders, so some of the difference may reflect system load.

**Trade-off.** Reuse helps successive requests while the model remains resident. A cache consumes memory between requests. A bounded cache should release idle recognizers and invalidate entries after a model replacement or a change to the thread budget.

## Four threads shared across two models

The first 12 clips contain 157.98 seconds of audio. Both models stayed resident and each had one untimed warm-up on the first clip. For every clip, a wall-clock timer began before either recognition call and stopped once both returned. The parallel timing includes spawning and joining the scoped thread. The totals sum those per-clip intervals.

| Schedule | Configured recognition threads | Elapsed time |
| --- | --- | ---: |
| Sequential, first pass | 4 for INT4, then 4 for FP32 | 5.170 s |
| Sequential, last pass | 4 for INT4, then 4 for FP32 | 4.756 s |
| **Sequential mean** | **4 at a time** | **4.963 s** |
| **Concurrent** | **2 for INT4 and 2 for FP32** | **3.635 s** |

The harness ran the sequential pass first, then the 2 + 2 schedule, two exploratory schedules with larger thread budgets, and the final sequential pass. The 2 + 2 result was **1.328 s** below the mean of the two sequential passes, a **26.8%** reduction. The concurrent schedule ran once. The spread between sequential passes gives a sense of timing variation. No confidence interval was estimated.

**Trade-off.** Concurrent A/B requires enough memory for both recognizers and their active buffers. It can increase competition for CPU and memory bandwidth. Peak memory and energy use were outside the test. The four-thread budget refers to configured recognition threads, without a processor affinity limit.

## Output checks and aggregate data

For each clip and precision, the harness hashed the transcript together with its serialized SRT subtitles. The hashes matched the corresponding warmed, four-thread reference for all 28 reopen comparisons and all 24 outputs in the 2 + 2 pass. This checks consistency on these inputs. It does not measure recognition accuracy.

In the CSV, each row reports one schedule. The sequential row averages two pass totals, which are also listed separately in the last two columns. Empty stage fields indicate work outside the timer or stages timed together. Reductions use unrounded seconds and the baseline in the same experiment. Each bar in the figure is relative to its own baseline.
