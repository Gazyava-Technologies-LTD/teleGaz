## 42 games and faster TinyASR comparisons

**Ctrl+G** opens the arcade. Find a safe route through the minefield, pilot the snake or spin **Газовый автомат** for one of eight transcript tools. Try a tool on a sample or preview the result on your own words. Your transcript stays intact. The [game guide](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.1.0/docs/ARCADE.md) is in Russian.

- **Faster repeat runs.** TinyASR keeps the last set of recognizers ready. In A/B mode, both models can share the CPU budget and run together. Use **Ctrl+K → Выгрузить модели из памяти** to release the cache.
- **Safer recording.** Stop a recording even when a model is unavailable. Save its audio with **Ctrl+Shift+S** and retry transcription later. TXT, SRT and WAV exports use a temporary file before committing the result.
- **More room in small windows.** Press **Ctrl+B** for the settings panel.

In two separate CPU experiments we measured 37.4% less elapsed time with reused recognizers and 26.8% less with concurrent A/B. The [timings, sample sizes and limitations](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.1.0/docs/PERFORMANCE.md) cover one Ryzen desktop.

### Portable downloads · x64 and ARM64

Choose the archive for your processor and check it against `SHA256SUMS.txt` before extracting. All six builds run without an installer. Download speech models from the app when you need them.

| System | Processor | Archive |
| --- | --- | --- |
| Windows | Intel or AMD x64 | `teleGaz-1.1.0-Windows-x64.zip` |
| Windows 11 on Arm | ARM64 | `teleGaz-1.1.0-Windows-arm64.zip` |
| macOS | Intel | `teleGaz-1.1.0-macOS-x64.zip` |
| macOS | Apple silicon | `teleGaz-1.1.0-macOS-arm64.zip` |
| Linux | x64 (`x86_64`) | `teleGaz-1.1.0-Linux-x64.tar.gz` |
| Linux | ARM64 (`aarch64`) | `teleGaz-1.1.0-Linux-arm64.tar.gz` |

- **Windows** — Extract to a writable folder and run `teleGaz.exe`. The executable is unsigned.
- **macOS** — Extract and open `teleGaz.app`. Its ad hoc signature has no Apple notarization. macOS may block the first launch.
- **Linux** — Extract to a writable folder and run `./teleGaz` in a graphical session. Both builds target Ubuntu 24.04 with X11 and Wayland support. See `runtime-libraries.txt` in the archive.

For an existing Windows or Linux setup, keep your models and settings and replace just the executable while the app is closed.

**Первый запуск.** Откройте **Модели → TinyASR INT4 → Скачать → Начать загрузку**. Затем перетащите запись в окно. Для аркады модели не нужны.

[Русское руководство](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.1.0/docs/RU.md) · [Source and build instructions](https://github.com/Gazyava-Technologies-LTD/teleGaz/tree/v1.1.0) · [Third-party notices](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.1.0/THIRD_PARTY.md)
