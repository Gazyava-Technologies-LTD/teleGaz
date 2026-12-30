## teleGaz 1.4.0 · GPU rendering for Soda 3D

[Open teleGaz Web](https://gazyava-technologies-ltd.github.io/teleGaz/) · [Watch the benchmark](https://gazyava-technologies-ltd.github.io/teleGaz/soda/) · [Руководство на русском](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.4.0/docs/RU.md)

[![Soda 3D gameplay with CPU and GPU timings](https://raw.githubusercontent.com/Gazyava-Technologies-LTD/teleGaz/v1.4.0/web/public/soda/soda-preview-1.4.0.gif)](https://gazyava-technologies-ltd.github.io/teleGaz/soda/)

### Desktop

- Open **Soda 3D** with **Ctrl+Shift+G**. The new wgpu renderer draws the restaurant, glass, ice, toppings and guests. If the graphics device is unavailable, the game falls back to CPU rendering.
- Press **F5** for the close-up. Aim with the mouse and hold the left button to pour. The stream follows the glass, hits the tongue and splashes.
- **F3** shows the renderer and delivered frame rate. **F4** toggles the wide view. **F6** switches between the default fast mode and 4× supersampling.
- Speech recognition stays on the CPU. The game needs no model weights.

### What the benchmark measures

During the F5 camera orbit, the fast renderer averaged **327.0 fps** versus **37.9 fps** for the CPU renderer. With 4× SSAA, the replay averaged **250.9 fps** and 74.5% of frames finished within 4.17 ms. These are offscreen timings including readback on a GTX 1660 SUPER, Windows x64, Vulkan, 1108 × 624, 200 frames per run. In the game window, the meter showed 144 fps while mixing with SSAA. [All scenes and timings](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.4.0/docs/figures/soda-gpu.csv).

### Что нового

В настольной «Газировке 3D» отрисовка перешла на GPU. Вблизи видны капли на стекле, трещинки во льду и брызги при подаче. Открой игру через **Ctrl+Shift+G**, нажми **F5** и зажми левую кнопку мыши. **F6** включает сглаживание SSAA 4×. Если важнее скорость, оставь быстрый режим. **F3** покажет, сколько кадров получает окно.

[Веб-версия 1.4.0](https://gazyava-technologies-ltd.github.io/teleGaz/) по-прежнему расшифровывает записи в браузере через TinyASR. Игра доступна на компьютере. Подпись в разделе «О программе» на обеих платформах теперь **GAZYAVA FOREVER**.

### Portable downloads

Choose the x64 or ARM64 archive for your processor and check it against [SHA256SUMS.txt](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/SHA256SUMS.txt) before extracting. All six builds run without an installer. Download speech models from the app when you need them.

| System | Processor | Archive |
| --- | --- | --- |
| Windows | Intel or AMD x64 | [teleGaz-1.4.0-Windows-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Windows-x64.zip) |
| Windows 11 on Arm | ARM64 | [teleGaz-1.4.0-Windows-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Windows-arm64.zip) |
| macOS | Intel | [teleGaz-1.4.0-macOS-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-macOS-x64.zip) |
| macOS | Apple silicon | [teleGaz-1.4.0-macOS-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-macOS-arm64.zip) |
| Linux | x64 (`x86_64`) | [teleGaz-1.4.0-Linux-x64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Linux-x64.tar.gz) |
| Linux | ARM64 (`aarch64`) | [teleGaz-1.4.0-Linux-arm64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.4.0/teleGaz-1.4.0-Linux-arm64.tar.gz) |

- **Windows** — Extract to a writable folder and run `teleGaz.exe`. The executable is unsigned.
- **macOS** — Extract and open `teleGaz.app`. Its ad hoc signature has no Apple notarization. macOS may block the first launch.
- **Linux** — Extract to a writable folder and run `./teleGaz` in a graphical session. Both builds target Ubuntu 24.04 with X11 and Wayland support. See `runtime-libraries.txt` in the archive.

For an existing Windows or Linux setup, keep your models and settings and replace just the executable while the app is closed.

**Первый запуск.** Открой **Модели → TinyASR INT4 → Скачать → Начать загрузку**. Затем перетащи записи в окно.

[Source and build instructions](https://github.com/Gazyava-Technologies-LTD/teleGaz/tree/v1.4.0) · [Third-party notices](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.4.0/THIRD_PARTY.md)
