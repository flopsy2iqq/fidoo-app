**Новое в 0.1.4.**

- **Пресеты.** Подсветка, клавиши, макросы и время сна сохраняются вместе под одним именем и включаются щелчком или сочетанием Ctrl и цифры. Прежние настройки остаются рядом карточкой «Как было».
- **Прошивка Fidoo поработала в настоящей QK61 V2**, и всё, что при этом нашлось, исправлено: режимы и рисунки не забываются без питания, заряд после прошивки верный с первого запуска.
- **После прошивки возвращается всё:** не только раскладка и макросы, но и подсветка, время сна и режим Windows или Mac.
- **Откат к заводской 0.0.6.** До сих пор вернуть QK61 V2 можно было только к старой 0.0.2.
- На странице «Клавиши» видно, в каком режиме клавиатура, Windows или Mac, и его можно сменить.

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

**New in 0.1.4:**

- **Presets.** Lighting, keys, macros and sleep times are kept together under one name. A click or Ctrl and a digit puts a preset on, and what was there before stays next to it.
- **The Fidoo firmware has run on a real QK61 V2**, and all that came up there is fixed: modes and drawings survive without power, and the battery level is right from the first start.
- **Everything comes back after flashing:** not only the keymap and macros, but lighting, sleep times and the Windows or Mac mode as well.
- **A way back to the factory's 0.0.6.** Until now the QK61 V2 could only go back to the old 0.0.2.
- The Keys page shows whether the keyboard is in the Windows or the Mac mode and can change it.

Fidoo App sets up the CIDOO QK61 V1, QK61 V2 and QK75: lighting with live miniatures, drawings key by key, a keymap editor with a draft and undo, presets, macros, and automatic copies before every write.

For the QK61 V2 there is also a firmware of our own, with 56 new modes for the keys and 22 for the indicator, drawings, the battery level, sleep times and settings over the dongle, and a way back to the factory's. **It is a trial build:** so far it has run on one real QK61 V2. Install it from the Keyboard page of the app, which saves a copy of the keymap first.
