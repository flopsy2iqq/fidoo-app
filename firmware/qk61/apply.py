#!/usr/bin/env python3
"""Turns a checkout of the open QMK port for the CIDOO QK61 into the Fidoo firmware.

usage: apply.py <QMK folder>

Every change names the text that it replaces, so a different version of the port stops here instead of
giving a keyboard that does something else.

SPDX-License-Identifier: GPL-2.0-or-later
"""
import pathlib
import re
import shutil
import sys

KEYBOARD = "keyboards/qk61"
ENGINE = "light kit text nature space motion scenes games typing lamp".split()

# These switches make the program smaller by 800 bytes.
SMALLER = "-fipa-pta -fno-tree-ch -fno-tree-loop-im -fno-move-loop-invariants -fno-inline-small-functions"


def lowest_bit(text: str) -> str:
    """The number of the lowest set bit: a loop instead of a table with 256 bytes."""
    start = text.index("const uint8_t __lowest_bit_bitmap[] =\n")
    end = text.index("};\n", start) + 3
    table = [int(n) for n in re.findall(r"\b\d\b(?=,|\n\})", text[start:end])]
    if table != [0] + [(n & -n).bit_length() - 1 for n in range(1, 256)]:
        raise ValueError("the table of the lowest bits is another one")
    loop = (
        "static uint8_t lowest_bit(uint8_t bits) {\n    uint8_t n = 0;\n"
        "    while (bits && !(bits & 1)) {\n        bits >>= 1;\n        n++;\n    }\n    return n;\n}\n"
    )
    text, uses = re.subn(r"__lowest_bit_bitmap\[(USB->[TR]XIFM)\]", r"lowest_bit(\1)", text[:start] + loop + text[end:])
    if uses != 2 or "__lowest_bit_bitmap" in text:
        raise ValueError("the table of the lowest bits has other uses")
    return text


def hue_wheel(text: str) -> str:
    """The colours of the factory's indicator modes. One part of each is full and one is dark, so only the third has
    to be listed: 256 bytes instead of 768."""
    start = text.index("uint8_t LED_Mix_Colour_Tab[256][3] = {\n")
    end = text.index("};\n", start) + 3
    colours = [tuple(map(int, c)) for c in re.findall(r"\{ *(\d+), *(\d+), *(\d+)\}", text[start:end])]
    # up to which entry, the part that is full, the part that is listed
    arcs = [(82, 0, 1), (113, 1, 0), (144, 1, 2), (175, 2, 1), (226, 2, 0), (256, 0, 2)]
    listed = []
    for n, colour in enumerate(colours):
        _, full, third = next(arc for arc in arcs if n < arc[0])
        listed.append(colour[third])
        if colour != tuple(255 if part == full else colour[third] if part == third else 0 for part in range(3)):
            raise ValueError(f"colour {n} of the indicator does not fit: {colour}")
    if len(listed) != 256:
        raise ValueError(f"{len(listed)} colours of the indicator instead of 256")
    rows = "".join("    " + ", ".join(map(str, listed[n : n + 16])) + ",\n" for n in range(0, 256, 16))
    code = "static const uint8_t Logo_Wheel[256] = {\n" + rows + "};\n\nstatic void Logo_Hue(uint8_t n) {\n"
    code += "    uint8_t part[3] = {0, 0, 0}, full, third;\n"
    for n, (limit, full, third) in enumerate(arcs):
        condition = "" if limit == 256 else f"if (n < {limit}) "
        code += ("    " if not n else " else ") + condition + "{\n" + f"        full = {full}, third = {third};\n    }}"
    code += "\n    part[full]  = 255;\n    part[third] = Logo_Wheel[n];\n"
    code += "    Logo_Pwm_R  = part[0];\n    Logo_Pwm_G  = part[1];\n    Logo_Pwm_B  = part[2];\n}\n"
    text, uses = re.subn(
        r"Logo_Pwm_R = LED_Mix_Colour_Tab\[(.+)\]\[0\];\n *Logo_Pwm_G = LED_Mix_Colour_Tab\[\1\]\[1\];\n"
        r" *Logo_Pwm_B = LED_Mix_Colour_Tab\[\1\]\[2\];\n",
        r"Logo_Hue(\1);\n",
        text[:start] + "\0" + text[end:],
    )
    if uses != 5 or "LED_Mix_Colour_Tab" in text:
        raise ValueError("the colours of the indicator have other uses")
    return text.replace("\0", code)


def one_name(text: str) -> str:
    """The three Bluetooth names differ in their last digit only, so one of them is enough."""
    start = text.index("    } else if (Commad == USER_BLE1_WRITE_NAME) {\n")
    end = text.index("    }\n\n    es_spi_send_recv_by_dma(", start)
    if text[start:end].count("else if (Commad == USER_BLE") != 3:
        raise ValueError("the names are written in another way")
    return text[:start] + (
        "    } else if (Commad >= USER_BLE1_WRITE_NAME && Commad <= USER_BLE3_WRITE_NAME) {\n"
        "        const uint8_t length = strlen(USER_BlE1_NAME);\n"
        "        g_es_spi_tx_buf[3] = ((USER_BlE_ID >> 8) & 0XFF);\n"
        "        g_es_spi_tx_buf[4] = (USER_BlE_ID & 0X00FF);\n"
        "        g_es_spi_tx_buf[5] = length;\n"
        "        memcpy(&g_es_spi_tx_buf[6], USER_BlE1_NAME, length);\n"
        "        g_es_spi_tx_buf[5 + length] += Commad - USER_BLE1_WRITE_NAME;\n"
    ) + text[end:]


# path: [(old text, new text, how often the old text is there)]. A missing old text means "at the end". A function
# gets the whole text and gives it back.
CHANGES = {
    f"{KEYBOARD}/rules.mk": [
        (
            None,
            f"\n# Fidoo\nMAGIC_ENABLE = no\nRGB_MATRIX_CUSTOM_KB = yes\nEXTRAFLAGS += {SMALLER} -DCRT1_AREAS_NUMBER=1\nSRC += fidoo.c small.S\n"
            + "".join(f"SRC += light/{n}.c\n" for n in ENGINE),
            1,
        ),
    ],
    f"{KEYBOARD}/config.h": [
        # The names of the factory's firmware: paired computers keep recognising the keyboard.
        ('#define USER_BlE1_NAME              "QK61-1"', '#define USER_BlE1_NAME              "CIDOO QK61-1"', 1),
        ('#define USER_BlE2_NAME              "QK61-2"', '#define USER_BlE2_NAME              "CIDOO QK61-2"', 1),
        ('#define USER_BlE3_NAME              "QK61-3"', '#define USER_BlE3_NAME              "CIDOO QK61-3"', 1),
        (None, "\n#define RGB_MATRIX_DEFAULT_MODE RGB_MATRIX_CUSTOM_fidoo\n", 1),
    ],
    f"{KEYBOARD}/common/rdmctmzt_common.h": [
        # Nothing is known about the charge at the first start, see user_battery.c.
        ("#define INIT_BATT_NUMBER            (50)\n", "#define INIT_BATT_NUMBER            (0)\n", 1),
        ('#include "user_system.h"\n', '#include "user_system.h"\n#include "fidoo.h"\n', 1),
        # The keycodes in the order of the factory's firmware, so that a keymap from there stays right.
        ("    U_EE_CLR,\n    QMK_DEBOUNCE,\n#if LOGO_LED_ENABLE", "    U_EE_CLR,\n#if LOGO_LED_ENABLE", 1),
        (
            "    LOGO_SPD,\n#endif\n    QMK_KB_2P4G_PAIR,",
            "    LOGO_SPD,\n#endif\n    QMK_DEBOUNCE,\n    QMK_KB_2P4G_PAIR,",
            1,
        ),
    ],
    f"{KEYBOARD}/common/user_eeprom.c": [
        # The table has 64 bytes more than the memory, but the limits did not count them: the last 64 bytes
        # of the macros were lost, and a damaged log could write behind the table.
        ("#define NB_OF_VAR             (EEPROM_SIZE)\n", "#define NB_OF_VAR             (EEPROM_SIZE + NB_OF_PRIVATE_VAR)\n", 1),
        (
            "            if(((*(__IO uint32_t *)var_idx) >> 16) < NB_OF_VAR)\n",
            "            if(((*(__IO uint32_t *)var_idx) >> 16) < (NB_OF_VAR / 2 + 1))\n",
            2,
        ),
    ],
    f"{KEYBOARD}/common/rdmctmzt_common.c": [
        # Without the matrix no frame is ever drawn, and the settings were never saved.
        (
            "(gpio_read_pin(ES_SPI_ACK_IO)) || (!Led_Flash_Busy)) {",
            "(gpio_read_pin(ES_SPI_ACK_IO)) || (!Led_Flash_Busy && rgb_matrix_is_enabled())) {",
            1,
        ),
        ("        eeconfig_disable();\n", "        fidoo_forget();\n        eeconfig_disable();\n", 1),
        # Numbers of one byte begin anew by themselves, and nobody counts that far.
        *(
            (f"        if ({count} >= 255) {{\n            {count} = 0;\n        }}\n", "", 1)
            for count in ("Systick_Led_Count", "Logo_Flash_Count", "Logo_Led_Count", "Batt_Led_Count")
        ),
    ],
    # The factory's radio test starts when a status of the module looks a certain way. Nobody needs it.
    f"{KEYBOARD}/common/user_emi.h": [("extern bool Emi_Test_Start;\n", "enum { Emi_Test_Start = 0 };\n", 1)],
    f"{KEYBOARD}/common/user_emi.c": [("bool Emi_Test_Start = false;\n", "", 1)],
    f"{KEYBOARD}/common/user_spi.c": [
        one_name,
        ("\n        if (0XBB == Data[10]) {\n            Emi_Test_Start = true;\n            Emi_Init();\n        }\n", "", 1),
        (
            "    if ((!app_2g4_buffer_empty()) && (!Spi_Send_Recv_Flg) && (!gpio_read_pin(ES_SPI_ACK_IO))) {\n",
            "    if (fidoo_line() && !app_2g4_buffer_empty()) {\n",
            1,
        ),
        ("                    if (Usb_Change_Mode_Wakeup) {\n", "                    if (Usb_Change_Mode_Wakeup && fidoo_may_sleep()) {\n", 1),
        (
            "            Keyboard_Status.System_Led_Status = Data[7];\n",
            "            Keyboard_Status.System_Led_Status = fidoo_lamps(Data[7]);\n",
            1,
        ),
        (
            "            } else if (Data[3] == USER_SLEEP_FIAL) {\n",
            "            } else if (Data[3] == USER_SLEEP_FIAL) {\n                fidoo_sleep_refused();\n",
            1,
        ),
    ],
    f"{KEYBOARD}/common/three_mode.c": [
        (
            "void es_send_raw_hid(uint8_t *data, uint8_t length) {\n",
            "void es_send_raw_hid(uint8_t *data, uint8_t length) {\n"
            "    if (Keyboard_Info.Key_Mode == QMK_2P4G_MODE) {\n        fidoo_radio_answer(data, length);\n        return;\n    }\n",
            1,
        ),
    ],
    f"{KEYBOARD}/common/user_led_custom.c": [
        ("|| (!Led_Power_Up)) {", "|| (!Led_Power_Up) || fidoo_dark()) {", 1),
    ],
    f"{KEYBOARD}/common/user_system.c": [
        # The same level is there already from the line before last.
        *(
            (f"    {level}({pin});\n    gpio_set_pin_output({pin});\n    {level}({pin});\n", f"    {level}({pin});\n    gpio_set_pin_output({pin});\n", 1)
            for level, pin in (
                ("gpio_write_pin_low", "ES_LED_POWER_IO"),
                ("gpio_write_pin_high", "ES_SDB_POWER_IO"),
                ("gpio_write_pin_high", "ES_WUKEUP_IO"),
            )
        ),
        (
            "    Led_Power_Up = false;\n    Emi_Test_Start = false;\n",
            "    Led_Power_Up = false;\n    fidoo_awake();\n",
            1,
        ),
        (
            '    printf("2P4G:%d BLE:%d POS:%d MODE:%d\\n", mode_2p4g, mode_ble, position, Keyboard_Info.Key_Mode);\n',
            "    (void)mode_2p4g;\n    (void)mode_ble;\n    (void)position;\n",
            1,
        ),
    ],
    f"{KEYBOARD}/qk61.c": [
        ("    Emi_Test_Start = false;\n", "", 1),
        (
            "    eeprom_driver_init();       // EEPROM initialization\n",
            "    eeprom_driver_init();       // EEPROM initialization\n    fidoo_start();\n",
            1,
        ),
        (
            "    if (Keyboard_Info.Logo_Only == LOGO_ONLY_ON) {\n        rgb_matrix_set_color_all(0, 0, 0);\n    }\n    Logo_Mode_Show();\n",
            "    fidoo_hide_keys();\n",
            1,
        ),
        # The key of Caps Lock takes part in the picture while Caps Lock is off.
        ("        } else {\n            rgb_matrix_set_color(LED_CAP_INDEX, 0, 0, 0);\n        }\n", "        }\n", 1),
        (
            "    Usb_Change_Mode_Delay = 0;\n    Usb_Change_Mode_Wakeup = false;\n",
            "    Usb_Change_Mode_Delay = 0;\n    Usb_Change_Mode_Wakeup = false;\n"
            "    if (!fidoo_record(keycode, record)) {\n        return false;\n    }\n",
            1,
        ),
    ],
    # The rest only makes the program smaller: these were the last users of floating point, of rand() and of a
    # table with the kinds of characters.
    f"{KEYBOARD}/common/user_battery.c": [
        ("    float temp_adc_offset = 0.0f;\n", "", 1),
        (
            "    temp_adc_offset = (float)((15 * adc_data_1) - adc_data_15) / 14;\n\n"
            "    if (temp_adc_offset > 0) {\n        adc_offset = (int16_t)(temp_adc_offset + 0.5);\n"
            "    } else {\n        adc_offset = (int16_t)(temp_adc_offset - 0.5);\n    }\n\n"
            "    adc_gain   = (uint16_t)((3584 * 1024) / (float)(adc_data_15 - adc_data_1) + 0.5);\n",
            "    int32_t rise = adc_data_15 - adc_data_1, bias = 15 * adc_data_1 - adc_data_15;\n"
            "    adc_offset = (int16_t)((bias > 0 ? bias + 7 : bias - 7) / 14);\n"
            "    adc_gain   = (uint16_t)(rise > 0 ? (3584 * 1024 + rise / 2) / rise : 1024);\n",
            1,
        ),
        # On the cable the charge counts on from the saved value. After flashing there is none, so it gets measured.
        ("    if (gpio_read_pin(ES_USB_POWER_IO)) {\n", "    if (gpio_read_pin(ES_USB_POWER_IO) && Keyboard_Info.Batt_Number) {\n", 1),
    ],
    f"{KEYBOARD}/common/user_logo_custom.c": [hue_wheel],
    "lib/chibios-contrib/os/hal/ports/ES32/LLD/USBv1/hal_usb_lld.c": [lowest_bit],
    # A tick of the clock is a millisecond, so there is nothing to convert, and waiting takes no 64-bit division.
    "platforms/chibios/timer.c": [
        (
            '#include "timer.h"\n',
            '#include "timer.h"\n\n_Static_assert(CH_CFG_ST_FREQUENCY == 1000, "a tick is a millisecond");\n'
            "#undef TIME_I2MS\n#define TIME_I2MS(ticks) (ticks)\n",
            1,
        ),
    ],
    "lib/chibios/os/rt/include/chtime.h": [("typedef uint64_t time_conv_t;\n", "typedef uint32_t time_conv_t;\n", 1)],
    "quantum/send_string/send_string.c": [
        ("while (isdigit(ascii_code)) {", "while (ascii_code >= '0' && ascii_code <= '9') {", 1),
    ],
    "lib/chibios-contrib/os/common/ext/CMSIS/ES32/FS026/md/md_rcu.c": [
        ("    double      fration;\n", "", 1),
        (
            "    fration = (double)md_rcu_get_pll0_fn(rcu) + ((double)md_rcu_get_pll0_fk(rcu) / (1 << 19));\n"
            "    PLL0_Frequency = (uint32_t)(PLL0_Ref_Frequency * fration / (1 << (md_rcu_get_pll0_fm(rcu) + 3)));\n",
            "    PLL0_Frequency = (uint32_t)(((uint64_t)PLL0_Ref_Frequency * (((uint64_t)md_rcu_get_pll0_fn(rcu) << 19) +\n"
            "                                 md_rcu_get_pll0_fk(rcu))) >> (md_rcu_get_pll0_fm(rcu) + 22));\n",
            1,
        ),
    ],
    "quantum/rgb_matrix/animations/digital_rain_anim.h": [
        ("rand() < RAND_MAX / RGB_DIGITAL_RAIN_DROPS", "random8_max(RGB_DIGITAL_RAIN_DROPS) == 0", 1),
    ],
}


def changed(raw: bytes, changes) -> bytes:
    """The text after the changes, with the line ends that it had."""
    text = raw.decode("latin-1")
    windows = "\r\n" in text
    text = text.replace("\r\n", "\n")
    for change in changes:
        if callable(change):
            text = change(text)
            continue
        old, new, times = change
        if old is None:
            text = text.rstrip("\n") + "\n" + new
            continue
        found = text.count(old)
        if found != times:
            raise ValueError(f"found {found} times instead of {times}:\n{old}")
        text = text.replace(old, new)
    if windows:
        text = text.replace("\n", "\r\n")
    return text.encode("latin-1")


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    qmk, here = pathlib.Path(sys.argv[1]), pathlib.Path(__file__).resolve().parent
    # First everything is tried, then everything is written.
    results = {}
    for path, changes in CHANGES.items():
        try:
            results[path] = changed((qmk / path).read_bytes(), changes)
        except ValueError as e:
            sys.exit(f"{path}: {e}")
    for path, data in results.items():
        (qmk / path).write_bytes(data)
    keyboard = qmk / KEYBOARD
    for name in ("fidoo.c", "fidoo.h", "small.S", "rgb_matrix_kb.inc", "spots.h"):
        shutil.copy(here / name, keyboard / name)
    (keyboard / "light").mkdir(exist_ok=True)
    for file in (here.parent.parent / "light").glob("*.[ch]"):
        shutil.copy(file, keyboard / "light" / file.name)
    print(f"changed {len(results)} files")


if __name__ == "__main__":
    main()
