## Batch transcription, file tabs and ZIP export

Drop 20 recordings into teleGaz, choose **ZIP** and pick a destination. Each recording gets a separate tab. Edit the first transcript while the next file runs. When the batch finishes, teleGaz writes one UTF-8 text file per successful recording into the archive.

| Save | Button | Shortcut |
| --- | --- | --- |
| The current transcript | **TXT** | Ctrl+S |
| Separate text files in a folder | **Все TXT** | Ctrl+Shift+E |
| One archive containing the text files | **ZIP** | Ctrl+Alt+E |

- **Switch tabs** with Ctrl+Tab and Ctrl+Shift+Tab. Use Ctrl+W to close a tab or Ctrl+H to see the full queue.
- **Pause after the current file** with **Пауза**. Click **Продолжить** to resume. A failed file leaves the rest of the queue running.
- **Choose the destination early.** The export includes tabs open when you request it. Closed and failed tabs are skipped. The app captures edits and each tab’s A/B selection when writing begins.
- **Keep the original names.** Two recordings called `interview.wav` and `interview.ogg` produce `interview.txt` and `interview (2).txt`. Folder export preserves existing files. ZIP replacement requires confirmation.

### Что нового в 1.2.0

Перетащи записи в окно или выдели несколько файлов через **Ctrl+O**. Каждая запись откроется в своей вкладке. **Ctrl+H** покажет всю очередь. Если файл не удалось обработать, открой его вкладку и нажми **Повторить**.

Нажми **Все TXT** для сохранения в папку или **ZIP** для одного архива. Место можно выбрать заранее. В режиме **A/B** проверь отметку **Выбран для TXT** на странице **Сравнить**. Оставь программу открытой до сообщения о сохранении.

### Portable downloads · x64 and ARM64

Choose the archive for your processor and check it against [SHA256SUMS.txt](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/SHA256SUMS.txt) before extracting. All six builds run without an installer. Download speech models from the app when you need them.

| System | Processor | Archive |
| --- | --- | --- |
| Windows | Intel or AMD x64 | [teleGaz-1.2.0-Windows-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-Windows-x64.zip) |
| Windows 11 on Arm | ARM64 | [teleGaz-1.2.0-Windows-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-Windows-arm64.zip) |
| macOS | Intel | [teleGaz-1.2.0-macOS-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-macOS-x64.zip) |
| macOS | Apple silicon | [teleGaz-1.2.0-macOS-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-macOS-arm64.zip) |
| Linux | x64 (`x86_64`) | [teleGaz-1.2.0-Linux-x64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-Linux-x64.tar.gz) |
| Linux | ARM64 (`aarch64`) | [teleGaz-1.2.0-Linux-arm64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.2.0/teleGaz-1.2.0-Linux-arm64.tar.gz) |

- **Windows** — Extract to a writable folder and run `teleGaz.exe`. The executable is unsigned.
- **macOS** — Extract and open `teleGaz.app`. Its ad hoc signature has no Apple notarization. macOS may block the first launch.
- **Linux** — Extract to a writable folder and run `./teleGaz` in a graphical session. Both builds target Ubuntu 24.04 with X11 and Wayland support. See `runtime-libraries.txt` in the archive.

For an existing Windows or Linux setup, keep your models and settings and replace just the executable while the app is closed.

**Первый запуск.** Открой **Модели → TinyASR INT4 → Скачать → Начать загрузку**. Затем перетащи записи в окно.

[Русское руководство](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.2.0/docs/RU.md) · [Source and build instructions](https://github.com/Gazyava-Technologies-LTD/teleGaz/tree/v1.2.0) · [Third-party notices](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.2.0/THIRD_PARTY.md)
