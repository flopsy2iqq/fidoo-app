**Новое в 0.1.5: настройка через донгл заработала.** В прежних версиях она не работала: программа писала «Клавиатура спит», хотя клавиатура печатала. Донгл, как оказалось, не передаёт данных программ вообще, и теперь Fidoo обходится без этого.

**Обновите прошивку Fidoo один раз по кабелю** на странице «Клавиатура». После этого кабель для настроек не нужен.

- Подсветка, клавиши, макросы, рисунки и пресеты меняются через донгл. Это медленнее кабеля, зато программа читает только то, что изменилось.
- Программа отличает уснувшую клавиатуру от той, чья прошивка не умеет говорить через донгл, и пишет, что делать.
- Проснувшись, клавиатура сама сообщает о себе, и связь возвращается сразу.
- Если связь с радиомодулем внутри клавиатуры замрёт, прошивка восстановит её сама.

Fidoo App настраивает клавиатуры CIDOO QK61 V1, QK61 V2 и QK75:

- Подсветка с живым видом каждого режима и отдельной настройкой индикатора
- Рисунки: каждую клавишу можно закрасить отдельно
- Редактор раскладки с черновиком, отменой, поиском и вторым действием при удержании
- Пресеты: всё сразу под одним именем
- Макросы из простых шагов
- Копия раскладки перед каждой записью, сохранение в файл и из файла
- Прошивка Fidoo для QK61 V2: 56 новых режимов для клавиш и 22 для индикатора, рисунки, заряд в процентах, время сна и настройка через донгл без кабеля
- Возврат QK61 V2 к заводской прошивке

**Прошивка Fidoo пробная:** из настоящих клавиатур она проверена на одной QK61 V2. Ставьте её со страницы «Клавиатура» в программе: там сначала сохраняется копия раскладки. Программа работает и с заводской прошивкой.

Файл для Windows не подписан, поэтому система может предупредить о неизвестном издателе. На Linux сначала выполните `chmod +x fidoo-app-linux-x64`, правило udev есть в README.

| Файл | Что это |
| --- | --- |
| `fidoo-app-windows-x64.exe` | Программа для Windows 10 и 11 |
| `fidoo-app-linux-x64` | Программа для Linux |
| `fidoo-firmware-qk61-v2.bin` | Прошивка, программа скачивает её сама |
| `fidoo-firmware-qk61-v2-source.tar.gz` | Исходники прошивки |

---

**New in 0.1.5: settings over the dongle work.** In earlier versions they did not: the app said that the keyboard was asleep while it was typing. The dongle turned out to pass no data of programs at all, and now Fidoo manages without.

**Update the Fidoo firmware once over the cable** on the Keyboard page. After that no cable is needed for settings.

- Lighting, keys, macros, drawings and presets change over the dongle. This is slower than the cable, but the app reads only what has changed.
- The app tells a sleeping keyboard from one whose firmware cannot talk through the dongle, and says what to do.
- A keyboard that wakes up reports by itself, and the connection is back at once.
- If the link to the wireless module inside the keyboard gets stuck, the firmware frees it by itself.

Fidoo App sets up the CIDOO QK61 V1, QK61 V2 and QK75: lighting with live miniatures, drawings key by key, a keymap editor with a draft and undo, presets, macros, and automatic copies before every write.

For the QK61 V2 there is also a firmware of our own, with 56 new modes for the keys and 22 for the indicator, drawings, the battery level, sleep times and settings over the dongle, and a way back to the factory's. **It is a trial build:** so far it has run on one real QK61 V2. Install it from the Keyboard page of the app, which saves a copy of the keymap first.
