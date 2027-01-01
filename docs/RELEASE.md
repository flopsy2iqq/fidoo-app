**Новое в 0.1.8: установка прошивки проще и надёжнее, донгл находится сразу.**

- **Прошивка с первого экрана.** Пока в QK61 V2 заводская прошивка, программа начинается с установки Fidoo: одна кнопка, искать её больше не нужно. Остальное открывается после неё. Кто потом вернёт заводскую, тому программа остаётся открытой.
- **Установка больше не зависает.** Если клавиатура не ответила при сохранении копии, берётся раскладка, прочитанная при подключении. Если Esc осталась зажатой и загрузчик открылся снова, программа скажет об этом. Оборванная связь открывается заново сама.
- **Донгл отвечает без переподключения.** Раньше программа могла пропустить клавиатуру, которую только что перевели на донгл, и ждать до минуты. Теперь находит её за несколько секунд, на Windows и на Linux.
- **Страница «Клавиатура» теперь называется «Настройки».**
- Кнопка «Сохранить копию» больше не закрывает клавиатуру на экране.
- На странице «О программе» есть журнал для сообщений об ошибках. Клавиш и макросов в нём нет.

Прошивка прежняя, от 28 декабря: если она уже стоит, ставить её заново не нужно.

С прошивкой Fidoo кабель для настроек не нужен: подсветка, клавиши, макросы, рисунки и пресеты меняются и через донгл.

Fidoo App настраивает клавиатуры CIDOO QK61 V1, QK61 V2 и QK75:

- Подсветка с живым видом каждого режима и отдельной настройкой индикатора
- Рисунки: каждую клавишу можно закрасить отдельно
- Игры на клавишах и эквалайзер под звук компьютера
- Редактор раскладки с черновиком, отменой, поиском и вторым действием при удержании
- Пресеты: всё сразу под одним именем
- Макросы из простых шагов
- Копия раскладки перед каждой записью, сохранение в файл и из файла
- Прошивка Fidoo для QK61 V2: 56 новых режимов для клавиш и 22 для индикатора, рисунки, заряд в процентах, время сна и настройка через донгл без кабеля
- Установка прошивки одной кнопкой и такой же возврат к заводской

**Прошивка Fidoo пробная:** из настоящих клавиатур она проверена на трёх QK61 V2. Для QK61 V1 и QK75 её нет, они работают с заводской. Если в QK61 V2 стоит заводская новее 0.0.6, например 0.0.7, вернуться можно будет только к 0.0.6.

Файл для Windows не подписан, поэтому система может предупредить о неизвестном издателе. На Linux сначала выполните `chmod +x fidoo-app-linux-x64`.

| Файл | Что это |
| --- | --- |
| `fidoo-app-windows-x64.exe` | Программа для Windows 10 и 11 |
| `fidoo-app-linux-x64` | Программа для Linux |
| `fidoo-firmware-qk61-v2.bin` | Прошивка, программа скачивает её сама |
| `fidoo-firmware-qk61-v2-source.tar.gz` | Исходники прошивки |

---

**New in 0.1.8: the firmware installs more simply and more reliably, and the dongle is found at once.**

- **The firmware from the first screen.** While a QK61 V2 has the factory firmware, the app begins with the installation of Fidoo: one button, and nobody has to look for it. The rest opens after it. Whoever goes back to the factory's later is not locked out.
- **The installation no longer hangs.** If the keyboard does not answer while the copy is being made, the keymap that was read on connection is used. If Esc is still down and the loader opens once more, the app says so. A broken link opens anew by itself.
- **The dongle answers without being plugged in again.** The app could miss a keyboard that had just been switched to the dongle and wait for up to a minute. Now it finds it within seconds, on Windows and on Linux.
- **The Keyboard page is now called Settings.**
- The button "Save a copy" no longer closes the keyboard on the screen.
- The About page has a diary for bug reports. It holds no keys and no macros.

The firmware is still that of 28 December: if it is in already, there is no need to install it again.

With the Fidoo firmware no cable is needed for settings: lighting, keys, macros, drawings and presets change over the dongle too.

Fidoo App sets up the CIDOO QK61 V1, QK61 V2 and QK75: lighting with live miniatures, drawings key by key, games on the keys, a keymap editor with a draft and undo, presets, macros, and automatic copies before every write.

For the QK61 V2 there is also a firmware of our own, with 56 new modes for the keys and 22 for the indicator, drawings, the battery level, sleep times and settings over the dongle, and a way back to the factory's. **It is a trial build:** so far it has run on three real QK61 V2. There is none for the QK61 V1 and the QK75, which work with the factory's. If a QK61 V2 has a factory firmware newer than 0.0.6, such as 0.0.7, only 0.0.6 can be brought back.
