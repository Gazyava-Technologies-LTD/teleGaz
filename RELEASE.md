## teleGaz 1.3.0 · English and Russian interfaces, web settings and Soda 3D

[Open teleGaz Web](https://gazyava-technologies-ltd.github.io/teleGaz/) · [Руководство на русском](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.3.0/docs/RU.md)

Choose the interface language independently of the speech language. For example, transcribe Ukrainian audio with English menus. You can switch languages while your files run.

| Action | Desktop | Web |
| --- | --- | --- |
| Choose Russian or English | **Ctrl+,** → Settings | Gear in the header |
| See the version and project links | **F1** | Settings → About |
| Look up the latest desktop release | About → Check for updates | About → Check for updates |
| Open **Soda 3D** | Cup icon, **Ctrl+Shift+G** or Arcade | Desktop only |

Update checks run on request through the public GitHub API. You decide whether to download an archive. Audio and transcripts stay on your device.

### Soda 3D

Mix a drink while you wait for a batch. Choose from **42 drinks, 42 syrups and 42 toppings**. In free play, try ginger ale, mint and a lime wheel. For a five-star order, match the four ingredients and their amounts without extras.

Press **1**, **2** or **3** to switch shelves. Hold the left mouse button to stir in circles, shake, or tip the glass. Pour past 360 ml to spill over the rim. Right-drag to look around the 3D restaurant. **F3** shows the frame rate and **F4** hides the panels. Press **Space** to stir, **Enter** to serve or **F5** to aim and pour by hand in close-up. The game runs in GPUI alongside the 42 arcade games. It needs no speech model.

### Что нового в 1.3.0

- **Настройки** открываются через **Ctrl+,** на компьютере и шестерёнку на сайте. Интерфейс можно переключать между русским и английским независимо от языка речи.
- **О программе** открывается по **F1** на компьютере или из настроек сайта. Кнопка **Проверить обновления** обращается к GitHub за номером последнего стабильного выпуска для компьютера. Скачивание и установка остаются за тобой.
- **Газировка 3D** открывается по кнопке со стаканчиком, через **Ctrl+Shift+G** или из Аркады. Выбери свободный режим или заказы. В каждом из трёх разделов по 42 позиции. Левой кнопкой можно мешать по кругу, трясти стакан и наклонять его к краю. Если налить больше 360 мл, напиток польётся на пол. Правой кнопкой осматривай ресторан. **F3** показывает частоту кадров, **F4** скрывает панели. **F5** включает ручную подачу крупным планом. Наведи на рот гостя и зажми левую кнопку мыши. Нажимай **1–3** для смены раздела, **Пробел** для размешивания и **Enter** для подачи.
- **[teleGaz Web](https://gazyava-technologies-ltd.github.io/teleGaz/)** обрабатывает записи в браузере через TinyASR INT4. Перетащи несколько файлов, исправь текст во вкладках и сохрани отдельный TXT или общий ZIP. Игра доступна в настольной версии.

### Portable downloads

Choose the x64 or ARM64 archive for your processor and check it against [SHA256SUMS.txt](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/SHA256SUMS.txt) before extracting. All six builds run without an installer. Download speech models from the app when you need them.

| System | Processor | Archive |
| --- | --- | --- |
| Windows | Intel or AMD x64 | [teleGaz-1.3.0-Windows-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-Windows-x64.zip) |
| Windows 11 on Arm | ARM64 | [teleGaz-1.3.0-Windows-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-Windows-arm64.zip) |
| macOS | Intel | [teleGaz-1.3.0-macOS-x64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-macOS-x64.zip) |
| macOS | Apple silicon | [teleGaz-1.3.0-macOS-arm64.zip](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-macOS-arm64.zip) |
| Linux | x64 (`x86_64`) | [teleGaz-1.3.0-Linux-x64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-Linux-x64.tar.gz) |
| Linux | ARM64 (`aarch64`) | [teleGaz-1.3.0-Linux-arm64.tar.gz](https://github.com/Gazyava-Technologies-LTD/teleGaz/releases/download/v1.3.0/teleGaz-1.3.0-Linux-arm64.tar.gz) |

- **Windows** — Extract to a writable folder and run `teleGaz.exe`. The executable is unsigned.
- **macOS** — Extract and open `teleGaz.app`. Its ad hoc signature has no Apple notarization. macOS may block the first launch.
- **Linux** — Extract to a writable folder and run `./teleGaz` in a graphical session. Both builds target Ubuntu 24.04 with X11 and Wayland support. See `runtime-libraries.txt` in the archive.

For an existing Windows or Linux setup, keep your models and settings and replace just the executable while the app is closed.

**Первый запуск.** Открой **Модели → TinyASR INT4 → Скачать → Начать загрузку**. Затем перетащи записи в окно.

[Source and build instructions](https://github.com/Gazyava-Technologies-LTD/teleGaz/tree/v1.3.0) · [Third-party notices](https://github.com/Gazyava-Technologies-LTD/teleGaz/blob/v1.3.0/THIRD_PARTY.md)
