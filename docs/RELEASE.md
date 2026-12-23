**Новое в 0.1.2.** Перед прошивкой программа говорит и о запасном пути: если клавиатура не запустится, загрузчик откроет кнопка сброса на плате. Окно для Linux проверяется при каждой сборке.

**Новое в 0.1.1.** Программа сама узнаёт по раскладке QK61 V2, заводская прошивка в ней 2024 или 2026 года. От этого зависит, что делают клавиши связи, сна и индикатора, раньше год нужно было выбирать самому.

Fidoo App настраивает клавиатуры CIDOO QK61 V1, QK61 V2 и QK75:

- Подсветка с живым видом каждого режима и отдельной настройкой индикатора
- Рисунки: каждую клавишу можно закрасить отдельно
- Редактор раскладки с черновиком, отменой, поиском и вторым действием при удержании
- Макросы из простых шагов
- Копия раскладки перед каждой записью, сохранение в файл и из файла
- Прошивка Fidoo для QK61 V2: 56 новых режимов для клавиш и 22 для индикатора, рисунки, заряд в процентах, время сна и настройка через донгл без кабеля
- Возврат QK61 V2 к заводской прошивке

**Прошивка Fidoo пробная:** на модели клавиатуры она проходит все проверки, но на настоящей её ещё не запускали. Ставьте её со страницы «Клавиатура» в программе: там сначала сохраняется копия раскладки. Программа работает и с заводской прошивкой.

Файл для Windows не подписан, поэтому система может предупредить о неизвестном издателе. На Linux сначала выполните `chmod +x fidoo-app-linux-x64`, правило udev есть в README.

| Файл | Что это |
| --- | --- |
| `fidoo-app-windows-x64.exe` | Программа для Windows 10 и 11 |
| `fidoo-app-linux-x64` | Программа для Linux |
| `fidoo-firmware-qk61-v2.bin` | Прошивка, программа скачивает её сама |
| `fidoo-firmware-qk61-v2-source.tar.gz` | Исходники прошивки |

---

**New in 0.1.2:** before flashing, the app also tells about the way out if the keyboard does not start: the reset button on the circuit board opens the loader. Every build now checks the window on Linux.

**New in 0.1.1:** the app recognises by the keymap whether a QK61 V2 has the factory firmware of 2024 or of 2026. It decides what the connection, sleep and indicator keys do, and you had to pick the year yourself before.

Fidoo App sets up the CIDOO QK61 V1, QK61 V2 and QK75: lighting with live miniatures, drawings key by key, a keymap editor with a draft and undo, macros, and automatic copies before every write.

For the QK61 V2 there is also a firmware of our own, with 56 new modes for the keys and 22 for the indicator, drawings, the battery level, sleep times and settings over the dongle, and a way back to the factory's. **It is a trial build:** it passes all checks on a simulated keyboard, but nobody has run it on a real one yet. Install it from the Keyboard page of the app, which saves a copy of the keymap first.
