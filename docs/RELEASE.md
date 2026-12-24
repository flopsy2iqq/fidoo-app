**Новое в 0.1.6: прошивка ставится сама, одной кнопкой, на Windows и на Linux.** Программа скачает файл, сохранит копию, запишет прошивку и вернёт раскладку, макросы и подсветку. От вас нужно одно: зажать Esc, когда программа попросит. Загрузчик клавиатуры открывается только с этой клавишей.

- **Донгл на Linux.** Когда система не пускала программу к донглу, та писала, что клавиатура не отвечает. Теперь она говорит об этом прямо, и кнопка «Разрешить доступ» решает дело без терминала.
- У режима «Прожектор» выбирается цвет. Для этого нужна прошивка из этой версии.
- Если для клавиатуры есть новая прошивка, программа предложит её вверху окна.
- К заводской прошивке QK61 V2 можно вернуться такой же одной кнопкой.

С прошивкой Fidoo кабель для настроек не нужен: подсветка, клавиши, макросы, рисунки и пресеты меняются и через донгл.

Fidoo App настраивает клавиатуры CIDOO QK61 V1, QK61 V2 и QK75:

- Подсветка с живым видом каждого режима и отдельной настройкой индикатора
- Рисунки: каждую клавишу можно закрасить отдельно
- Редактор раскладки с черновиком, отменой, поиском и вторым действием при удержании
- Пресеты: всё сразу под одним именем
- Макросы из простых шагов
- Копия раскладки перед каждой записью, сохранение в файл и из файла
- Прошивка Fidoo для QK61 V2: 56 новых режимов для клавиш и 22 для индикатора, рисунки, заряд в процентах, время сна и настройка через донгл без кабеля
- Возврат QK61 V2 к заводской прошивке

**Прошивка Fidoo пробная:** из настоящих клавиатур она проверена на двух QK61 V2. Ставьте её со страницы «Клавиатура» в программе. Программа работает и с заводской прошивкой.

Файл для Windows не подписан, поэтому система может предупредить о неизвестном издателе. На Linux сначала выполните `chmod +x fidoo-app-linux-x64`.

| Файл | Что это |
| --- | --- |
| `fidoo-app-windows-x64.exe` | Программа для Windows 10 и 11 |
| `fidoo-app-linux-x64` | Программа для Linux |
| `fidoo-firmware-qk61-v2.bin` | Прошивка, программа скачивает её сама |
| `fidoo-firmware-qk61-v2-source.tar.gz` | Исходники прошивки |

---

**New in 0.1.6: the firmware installs itself with one button, on Windows and on Linux.** The app downloads the file, saves a copy, writes the firmware and puts the keymap, macros and lighting back. Only one thing is left to you: holding Esc when the app asks for it. The keyboard's loader opens with this key only.

- **The dongle on Linux.** When the system kept the app away from the dongle, the app said that the keyboard did not answer. Now it says what is wrong, and the button "Allow access" settles it without a terminal.
- The Spotlight mode has a colour to choose. This takes the firmware of this version.
- If there is a newer firmware for the keyboard, the app offers it at the top of the window.
- The way back to the factory firmware of the QK61 V2 is one button too.

With the Fidoo firmware no cable is needed for settings: lighting, keys, macros, drawings and presets change over the dongle too.

Fidoo App sets up the CIDOO QK61 V1, QK61 V2 and QK75: lighting with live miniatures, drawings key by key, a keymap editor with a draft and undo, presets, macros, and automatic copies before every write.

For the QK61 V2 there is also a firmware of our own, with 56 new modes for the keys and 22 for the indicator, drawings, the battery level, sleep times and settings over the dongle, and a way back to the factory's. **It is a trial build:** so far it has run on two real QK61 V2. Install it from the Keyboard page of the app.
