/* Fidoo firmware for the CIDOO QK61 V2: what the open QMK port of this keyboard lacks.
 *
 * - The modes of the light engine in light/, for the keys and for the indicator on the right.
 * - Drawings that the user paints key by key. They live in the flash memory.
 * - A channel for Fidoo App (0x46) next to the usual channels of VIA, see docs/PROTOCOL.md.
 * - The same requests through the 2.4 GHz dongle, so no cable is needed. The dongle passes no data, so the lamps of the
 *   locks carry the requests and media codes the answers.
 * - The user's own times after which the lights go out and the keyboard falls asleep.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <stddef.h>
#include <string.h>

#include "common/rdmctmzt_common.h"
#include "dynamic_keymap.h"
#include "eeconfig.h"
#include "eeprom.h"
#include "nvm_dynamic_keymap.h"
#include "nvm_eeprom_eeconfig_internal.h"
#include "nvm_via.h"
#include "raw_hid.h"
#include "via.h"

#include "light/light.h"
#include "spots.h"

#define LAMP_TOP 63 /* the three LEDs of the indicator are 61 to 63, counted from below */
#define MINUTE 60000ul
#define NOTHING 255

/* The numbers of effects that Fidoo App uses. The factory's own ones come first and keep their numbers. */
#define FIRST_MODE 100
#define FIRST_DRAWING 200
#define FIDOO RGB_MATRIX_CUSTOM_fidoo
_Static_assert(FIDOO == 46, "the factory's firmware has 45 effects, the app counts on the same order");

extern rgb_led_t rgb_matrix_ws2812_array[RGB_MATRIX_LED_COUNT];

static const light_board board = {spots, SPOT_COUNT, SPOT_COLS, SPOT_ROWS};
static light_state       keys;
static light_lamp_state  lamp;
static light_facts       facts;

static uint32_t touched; /* when the user did something last */
static bool     save_due;
static uint32_t save_at;
static bool     loader_due;

/* ------------------------------------------------------------------------------------------ the store */

/* The loader has the first 32 KB of the flash memory, the program follows, and from 0x1BE00 on lies the emulated
 * EEPROM. The last seven pages before it are used here. The factory's firmware leaves them alone, but the loader does
 * not: when Windows puts files of its own on the loader's drive, they end up behind the program. So whatever is
 * neither a whole record nor a whole page of drawings gets erased as soon as its place is needed. All these addresses
 * count from the start of the flash memory. The running program sees itself at 0 instead. */
#define STORE_PAGE 0x200u
#define DRAWINGS 0x1B000u /* a page for every two drawings, and one to spare */
#define RECORDS 0x1BA00u  /* two pages with eight records of settings each */
#define STORE_END 0x1BE00u
#define RECORD_COUNT 16
#define SLOTS 8
#define PAIRS (SLOTS / 2)
#define DRAWING_PAGES ((RECORDS - DRAWINGS) / STORE_PAGE)
#define SLOT_SIZE 256u
#define INFO (STORE_PAGE - 4) /* a page with drawings ends with what is on it, the mark and the checksum */
#define PICTURE_SIZE (offsetof(light_picture, keys) + SPOT_COUNT * sizeof(light_rgb))
#define BASE (((SYSCFG->REMAP & SYSCFG_REMAP_REALBASE_MSK) >> SYSCFG_REMAP_REALBASE_POSS) << 12)

#define MARK 0xF1D0
#define LAMP_FACTORY 255

typedef struct {
    uint16_t  mark;
    uint8_t   version;
    uint8_t   check;
    uint32_t  number;      /* the record with the greatest number is the newest */
    uint8_t   keys;        /* what the Fidoo effect shows: 0 nothing, 100.. a mode, 200.. a drawing */
    uint8_t   before;      /* what the keys showed before they were switched off */
    uint8_t   lamp;        /* a mode of the indicator, or LAMP_FACTORY for one of the factory's */
    uint8_t   lamp_speed;
    uint8_t   dark, sleep; /* minutes without a key press, 0 for never */
    light_rgb own[LIGHT_LAMPS];
    uint8_t   length;
    uint8_t   text[LIGHT_TEXT];
    uint8_t   spare[7];
    uint8_t   end;         /* is written last, so it tells that the record is whole */
} settings_t;

_Static_assert(sizeof(settings_t) == 64, "a record takes 64 bytes");
_Static_assert(PICTURE_SIZE <= SLOT_SIZE - 4, "two drawings and the end of the page fit into a page");
_Static_assert(DRAWING_PAGES == PAIRS + 1, "one page is always to spare");

static const settings_t fresh = {
    .mark       = MARK,
    .version    = 1,
    .keys       = FIRST_MODE + LIGHT_aurora,
    .before     = FIRST_MODE + LIGHT_aurora,
    .lamp       = LIGHT_LAMP_charge,
    .lamp_speed = 128,
    .dark       = 3,
    .sleep      = 10,
    .own        = {{255, 0, 0}, {255, 255, 255}, {0, 0, 255}},
    .length     = 5,
    .text       = {6, 9, 4, 15, 15}, /* FIDOO */
    .end        = 0x5A,
};

static settings_t settings;
static uint8_t    record_place = NOTHING;
static bool       storable;

/* The drawing that is being changed. The others are shown straight from the flash memory. */
static union {
    light_picture picture;
    uint8_t       bytes[SLOT_SIZE];
    uint32_t      words[SLOT_SIZE / 4];
} canvas;
static uint8_t canvas_slot = NOTHING;
static bool    canvas_changed;
static uint8_t drawn;          /* a bit for every slot with a drawing in it */
static uint8_t home[PAIRS] = {NOTHING, NOTHING, NOTHING, NOTHING}; /* the page with the drawings of a pair */

#ifndef FIDOO_TEST
static const void *stored(uint32_t address) { return (const void *)(address - BASE); }

/* The program and, right behind it, the first values of its variables. */
static uint32_t image_size(void) {
    extern uint32_t __textdata_base__, __data_base__, __data_end__;
    return (uint32_t)&__textdata_base__ + ((uint32_t)&__data_end__ - (uint32_t)&__data_base__);
}
#endif

static uint8_t checksum(uint8_t sum, const void *from, uint16_t size) {
    const uint8_t *bytes = from;
    while (size--) sum = (uint8_t)((sum << 1 | sum >> 7) ^ *bytes++);
    return sum;
}

static bool blank(uint32_t address, uint32_t size) {
    const uint32_t *words = stored(address);
    for (; size; size -= 4) {
        if (*words++ != 0xFFFFFFFF) return false;
    }
    return true;
}

static bool line_free(void) { return !Init_Spi_Power_Up && !Spi_Send_Recv_Flg && !gpio_read_pin(ES_SPI_ACK_IO); }

/* Says every 2 ms whether a key may go to the wireless module. Were one edge of its line lost, no key would leave the
 * keyboard until the next start. So a line that has not moved for 200 ms counts as free again, and an answer that still
 * holds it is thrown away. */
bool fidoo_line(void) {
    static uint8_t busy;
    if (line_free()) {
        busy = 0;
    } else if (++busy == 100) {
        if (gpio_read_pin(ES_SPI_ACK_IO)) es_spi_send_recv_by_dma(USER_KEYBOARD_LENGTH, g_es_spi_rx_buf, (uint8_t *)0x1000);
        Spi_Send_Recv_Flg = 0;
    }
    return !busy;
}

/* The processor stands still while the flash memory works. Let the LEDs and the wireless module finish first. */
static void settle(void) {
    const uint32_t start = timer_read32();
    while (((DMA1->CHENSET & 0x4) || !line_free()) && timer_elapsed32(start) < 20) {
    }
}

static void erase(uint32_t address) {
    md_fc_ControlTypeDef job = {.SAddr = address, .SAddrC = ~address};
    if (blank(address, STORE_PAGE)) return;
    __disable_irq();
    md_fc_unlock();
    md_fc_page_erase(&job);
    md_fc_lock();
    __enable_irq();
}

static void program(uint32_t address, const uint32_t *words, uint16_t size) {
    for (; size; size -= 64, address += 64, words += 16) {
        md_fc_ControlTypeDef job = {.SAddr = address, .SAddrC = ~address, .BCnt = 64, .pU32Buf = (uint32_t *)words};
        __disable_irq();
        md_fc_unlock();
        md_fc_program(&job);
        md_fc_lock();
        __enable_irq();
    }
}

static uint32_t page_address(uint8_t page) { return DRAWINGS + page * STORE_PAGE; }

/* A drawing in the flash memory. Its pair must have a home. */
static const uint8_t *drawing(uint8_t slot) { return (const uint8_t *)stored(page_address(home[slot / 2])) + slot % 2 * SLOT_SIZE; }

/* Which pair lies on a page, which of its two drawings are there, and a number that grows with every writing. */
static uint8_t info_of(uint8_t pair, uint8_t there, uint8_t turn) { return pair | there << 2 | turn << 4; }
static uint8_t info_at(uint8_t page) { return ((const uint8_t *)stored(page_address(page)))[INFO]; }

static bool whole(uint8_t page) {
    const uint8_t *bytes = stored(page_address(page));
    return bytes[INFO + 1] == (MARK & 0xFF) && bytes[INFO + 2] == MARK >> 8 && bytes[INFO + 3] == checksum(0x5A, bytes, INFO + 3);
}

static uint8_t check_of(const settings_t *s) { return checksum(0x5A, &s->number, sizeof *s - offsetof(settings_t, number)); }

/* Every change goes into the next free place, so the memory wears evenly and a pulled cable costs the last change
 * at most. */
static void save_settings(void) {
    const uint16_t head = offsetof(settings_t, keys);
    if (!storable) return;
    if (record_place != NOTHING) {
        const settings_t *last = stored(RECORDS + record_place * sizeof settings);
        if (!memcmp(&last->keys, &settings.keys, sizeof settings - head)) return;
    }
    settings.number++;
    settings.check = check_of(&settings);
    settle();
    for (uint8_t n = 0; n < RECORD_COUNT; n++) {
        record_place           = (record_place + 1) % RECORD_COUNT;
        const uint32_t address = RECORDS + record_place * sizeof settings;
        if (!(address % STORE_PAGE)) erase(address);
        if (blank(address, sizeof settings)) {
            program(address, (const uint32_t *)&settings, sizeof settings);
            return;
        }
    }
}

/* Puts the canvas into its slot, or empties the slot. The two drawings of a pair go to the page that is to spare,
 * and only then their old page is erased. So whenever the power fails, one of the two is whole. */
static void write_slot(uint8_t slot, bool keep) {
    const uint8_t  pair = slot / 2, bit = 1 << slot % 2, old = home[pair];
    const uint8_t *from  = old == NOTHING ? NULL : stored(page_address(old));
    uint8_t        there = from ? from[INFO] >> 2 & 3 : 0, page = 0, sum = 0x5A;
    if (!storable) return;
    if (keep ? there & bit && !memcmp(canvas.bytes, drawing(slot), PICTURE_SIZE) : !(there & bit)) return;
    there ^= keep ? bit & ~there : bit;

    settle();
    home[pair] = NOTHING;
    if (there) {
        while (memchr(home, page, PAIRS) || page == old) page++;
        erase(page_address(page));
        for (uint16_t at = 0; at < STORE_PAGE; at += 64) {
            const uint8_t half = at / SLOT_SIZE;
            union {
                uint8_t  bytes[64];
                uint32_t words[16];
            } part;
            if (!(there >> half & 1)) memset(&part, 0xFF, sizeof part);
            else memcpy(&part, (half == slot % 2 ? canvas.bytes + at % SLOT_SIZE : from + at), sizeof part);
            if (at + 64 == STORE_PAGE) {
                part.bytes[60] = info_of(pair, there, from ? (from[INFO] >> 4) + 1 : 0);
                part.bytes[61] = MARK & 0xFF;
                part.bytes[62] = MARK >> 8;
                part.bytes[63] = checksum(sum, &part, 63);
            }
            sum = checksum(sum, &part, sizeof part);
            program(page_address(page) + at, part.words, sizeof part);
        }
        home[pair] = page;
    }
    if (from) erase(page_address(old));
}

static void save_canvas(void) {
    if (canvas_changed) write_slot(canvas_slot, true);
    canvas_changed = false;
}

static void open_canvas(uint8_t slot) {
    if (canvas_slot == slot) return;
    save_canvas();
    if (!storable && canvas_slot != NOTHING) drawn &= ~(1 << canvas_slot); /* there was no room for it */
    memset(&canvas, 0, sizeof canvas);
    if (storable && (drawn >> slot & 1)) {
        memcpy(canvas.bytes, drawing(slot), PICTURE_SIZE);
    } else {
        canvas.picture.under = LIGHT_NONE;
    }
    canvas_slot = slot;
}

static void load(void) {
    settings = fresh;
    storable = image_size() + BASE <= DRAWINGS;
    if (!storable) return;
    for (uint8_t place = 0; place < RECORD_COUNT; place++) {
        const settings_t *r = stored(RECORDS + place * sizeof settings);
        if (r->mark != MARK || r->version != fresh.version || r->end != fresh.end || r->check != check_of(r)) continue;
        if (record_place == NOTHING || r->number > settings.number) {
            settings     = *r;
            record_place = place;
        }
    }
    if (settings.length > LIGHT_TEXT) settings.length = 0;
    for (uint8_t page = 0; page < DRAWING_PAGES; page++) {
        if (!whole(page)) continue;
        uint8_t *place = &home[info_at(page) & 3], old = *place;
        *place = page;
        if (old == NOTHING) continue;
        /* The power failed between the writing of the new page and the erasing of the old one. */
        if ((uint8_t)(info_at(page) - info_at(old)) >> 4 > 7) *place = old, old = page;
        erase(page_address(old));
    }
    for (uint8_t pair = 0; pair < PAIRS; pair++) {
        if (home[pair] != NOTHING) drawn |= (info_at(home[pair]) >> 2 & 3) << pair * 2;
    }
}

static void save_soon(uint16_t wait) {
    save_due = true;
    save_at  = timer_read32() + wait;
}

/* ------------------------------------------------------------------------------------------- the light */

static uint8_t keys_now(void) {
    if (!rgb_matrix_is_enabled() || Keyboard_Info.Led_On_Off) return 0;
    return rgb_matrix_get_mode() == FIDOO ? settings.keys : rgb_matrix_get_mode();
}

static uint8_t lamp_now(void) {
    if (!rgb_matrix_is_enabled() || Keyboard_Info.Logo_On_Off || Keyboard_Info.Logo_Mode >= LOGO_OFF_MODE) return 0;
    return settings.lamp == LAMP_FACTORY ? Keyboard_Info.Logo_Mode : FIRST_MODE + settings.lamp;
}

static const light_picture *shown(void) {
    const uint8_t slot = settings.keys - FIRST_DRAWING;
    if (settings.keys < FIRST_DRAWING || slot >= SLOTS || !(drawn >> slot & 1)) return NULL;
    return slot == canvas_slot ? &canvas.picture : (const light_picture *)drawing(slot);
}

static void move_keys(uint16_t passed) {
    const hsv_t hsv = rgb_matrix_get_hsv();
    light_step(&keys, &board, &facts, (light_look){hsv.h, hsv.s, hsv.v, rgb_matrix_get_speed()}, passed);
}

static void start_keys(uint32_t seed) {
    uint8_t mode = LIGHT_NONE;
    if (settings.keys >= FIRST_DRAWING) {
        const light_picture *picture = shown();
        if (picture) mode = picture->under;
    } else if (settings.keys >= FIRST_MODE) {
        mode = settings.keys - FIRST_MODE;
    }
    light_start(&keys, mode, seed);
    move_keys(0); /* the colours may be asked for in the middle of a frame */
}

/* Shows an effect on the keys. For 0 the matrix stays on, because the indicator and Caps Lock depend on it. */
static void choose_keys(uint8_t n) {
    const bool factory = n && n < FIDOO;
    if (n && !factory && (uint8_t)(n - FIRST_MODE) >= LIGHT_MODE_COUNT && (uint8_t)(n - FIRST_DRAWING) >= SLOTS) return;
    if (n) settings.before = n;
    if (!factory) {
        settings.keys = n;
        start_keys(timer_read32());
    }
    Keyboard_Info.Led_On_Off = 0;
    rgb_matrix_enable_noeeprom();
    rgb_matrix_mode_noeeprom(factory ? n : FIDOO);
}

static bool lamp_exists(uint8_t n) { return n < LOGO_OFF_MODE || (uint8_t)(n - FIRST_MODE) < LIGHT_LAMP_COUNT; }

static void choose_lamp(uint8_t n) {
    if (!lamp_exists(n)) return;
    if (!rgb_matrix_is_enabled()) choose_keys(0);
    Keyboard_Info.Logo_On_Off = !n;
    if (n) {
        const bool own          = n >= FIRST_MODE;
        settings.lamp           = own ? n - FIRST_MODE : LAMP_FACTORY;
        Keyboard_Info.Logo_Mode = own ? LOGO_LIGHT_MODE : n;
        light_lamp_start(&lamp, settings.lamp, timer_read32());
    }
    Logo_Init();
}

static void light_all(bool on) {
    Keyboard_Info.Led_On_Off = Keyboard_Info.Logo_On_Off = !on;
    if (!on) return;
    if (!keys_now()) choose_keys(settings.before);
    if (!rgb_matrix_get_val()) rgb_matrix_sethsv_noeeprom(rgb_matrix_get_hue(), rgb_matrix_get_sat(), RGB_MATRIX_MAXIMUM_BRIGHTNESS / 2);
}

static bool worth_a_stop(uint8_t n) {
    if (n >= FIRST_DRAWING) return n - FIRST_DRAWING < SLOTS && (drawn >> (n - FIRST_DRAWING) & 1);
    if (n >= FIRST_MODE) return n - FIRST_MODE < LIGHT_MODE_COUNT;
    return n && n < FIDOO;
}

/* From one effect to the next: the factory's, the own ones, the drawings. The number runs over from 255 to 0. */
static void next_keys(bool back) {
    uint8_t n = keys_now() ? keys_now() : settings.before;
    do {
        n = back ? n - 1 : n + 1;
    } while (!worth_a_stop(n));
    choose_keys(n);
}

/* The same for the indicator, with a stop at 0, where it is off. */
static void next_lamp(bool back) {
    uint8_t n = lamp_now();
    do {
        n = back ? n - 1 : n + 1;
    } while (!lamp_exists(n));
    choose_lamp(n);
}

static void toggle_lamp(void) {
    if (lamp_now()) {
        choose_lamp(0);
        return;
    }
    choose_lamp(settings.lamp == LAMP_FACTORY ? Keyboard_Info.Logo_Mode : FIRST_MODE + settings.lamp);
    if (!Keyboard_Info.Logo_Brightness) Keyboard_Info.Logo_Brightness = LOGO_MAX_BRIGHTNESS;
}

bool fidoo_record(uint16_t keycode, keyrecord_t *record) {
    const bool down = record->event.pressed;
    switch (keycode) {
        case QK_RGB_MATRIX_MODE_NEXT:
        case QK_UNDERGLOW_MODE_NEXT:
            if (down) next_keys(get_mods() & MOD_MASK_SHIFT);
            break;
        case QK_RGB_MATRIX_MODE_PREVIOUS:
        case QK_UNDERGLOW_MODE_PREVIOUS:
            if (down) next_keys(!(get_mods() & MOD_MASK_SHIFT));
            break;
        case QK_RGB_MATRIX_TOGGLE:
        case QK_UNDERGLOW_TOGGLE:
        case RGB_RTOG:
            if (down) light_all(!keys_now() && !lamp_now());
            break;
        case QK_RGB_MATRIX_ON:
        case QK_RGB_MATRIX_OFF:
            if (down) light_all(keycode == QK_RGB_MATRIX_ON);
            break;
        case LOGO_TOG:
            if (down) toggle_lamp();
            break;
        case LOGO_MOD:
        case LOGO_RMOD:
            if (down) next_lamp(keycode == LOGO_RMOD);
            break;
        case LOGO_SPI:
        case LOGO_SPD:
            if (settings.lamp == LAMP_FACTORY) return true;
            if (down) {
                const int16_t speed = settings.lamp_speed + (keycode == LOGO_SPI ? 32 : -32);
                settings.lamp_speed = speed < 0 ? 0 : speed > 255 ? 255 : speed;
            }
            break;
        case QK_CLEAR_EEPROM:
            if (down) fidoo_forget();
            return true;
        default:
            return true;
    }
    if (down) {
        Save_Flash_Set();
        save_soon(3000);
    }
    return false;
}

static uint16_t since(uint32_t *last) {
    const uint32_t now = timer_read32(), passed = now - *last;
    *last = now;
    return passed > 100 ? 100 : passed;
}

static void look_around(void) {
    facts.battery  = Keyboard_Info.Batt_Number;
    facts.charging = es_stdby_pin_state == 1;
    facts.caps     = host_keyboard_led_state().caps_lock;
    facts.lock     = Keyboard_Info.Win_Lock;
    facts.link     = Keyboard_Info.Key_Mode == QMK_USB_MODE ? 0 : Keyboard_Info.Key_Mode == QMK_2P4G_MODE ? 1 : 1 + Keyboard_Info.Ble_Channel;
    facts.length   = settings.length;
    memcpy(facts.text, settings.text, sizeof facts.text);
}

/* QMK draws a frame in five parts, one in every round of the main loop. */
void fidoo_keys(uint8_t led_min, uint8_t led_max, bool first) {
    static uint32_t      last;
    const light_picture *picture = shown();
    if (first) {
        look_around();
        move_keys(since(&last));
    }
    for (uint8_t i = led_min; i < led_max && i < SPOT_COUNT; i++) {
        light_rgb c;
        light_key(&keys, picture, i, &c);
        rgb_matrix_set_color(i, c.r, c.g, c.b);
    }
}

/* Some of the factory's effects leave old colours in place, so all the keys are covered every time. */
void fidoo_hide_keys(void) {
    if (!Keyboard_Info.Led_On_Off && Keyboard_Info.Logo_Only != LOGO_ONLY_ON) return;
    for (uint8_t i = 0; i < SPOT_COUNT; i++) rgb_matrix_set_color(i, 0, 0, 0);
}

static light_rgb colour_of(uint8_t led) {
    const rgb_led_t c = rgb_matrix_ws2812_array[led];
    return (light_rgb){c.r, c.g, c.b};
}

/* QMK calls this once in a frame, when all the keys have their colours. */
bool rgb_matrix_indicators_kb(void) {
    static uint32_t last;
    const uint16_t  passed = since(&last);

    if (settings.lamp == LAMP_FACTORY || Keyboard_Info.Logo_On_Off) {
        /* The factory's modes make a step in every call and expect one call every 10 ms. */
        uint8_t steps = Logo_Led_Count > 5 ? 5 : Logo_Led_Count;
        do {
            Logo_Led_Count = steps ? 1 : 0;
            Logo_Mode_Show();
        } while (steps && --steps);
    } else {
        /* The keys at the right edge: Backspace, Enter and the last one below. */
        const light_rgb  near[LIGHT_LAMPS] = {colour_of(13), colour_of(40), colour_of(60)};
        const light_look look = {Keyboard_Info.Logo_Colour, (uint8_t)~Keyboard_Info.Logo_Saturation, Keyboard_Info.Logo_Brightness, settings.lamp_speed};
        light_rgb        out[LIGHT_LAMPS];
        look_around();
        light_lamp_step(&lamp, &facts, look, passed, near, settings.own, out);
        for (uint8_t i = 0; i < LIGHT_LAMPS; i++) rgb_matrix_set_color(LAMP_TOP - i, out[i].r, out[i].g, out[i].b);
    }
    return rgb_matrix_indicators_user();
}

/* ------------------------------------------------------------------------------------------- the sleep */

static bool          unlit;
static volatile bool overdue, refused;
static bool          asked;
static uint8_t       refusals;
static uint32_t      asked_at;

/* True if the LEDs need no power: it is time to be dark, or everything has been black for a while. */
bool fidoo_dark(void) {
    static uint32_t lit;
    const uint32_t  now   = timer_read32();
    const uint8_t  *parts = (const uint8_t *)rgb_matrix_ws2812_array;
    if (unlit) return true;
    for (uint16_t i = 0; i < sizeof rgb_matrix_ws2812_array; i++) {
        if (parts[i]) {
            lit = now;
            return false;
        }
    }
    return now - lit > 2000;
}

/* The wireless module wants to sleep after some minutes. It may when the user's own time is up or when there is
 * nobody at the other end. */
bool fidoo_may_sleep(void) { return overdue || Keyboard_Status.System_Connect_Status != KB_MODE_CONNECT_OK; }

void fidoo_sleep_refused(void) { refused = true; }

static void rest(uint32_t now) {
    const bool     battery = Keyboard_Info.Key_Mode != QMK_USB_MODE && !es_stdby_pin_state;
    const uint32_t idle    = now - touched;

    unlit   = battery && settings.dark && idle >= settings.dark * MINUTE;
    overdue = battery && settings.sleep && idle >= settings.sleep * MINUTE;
    if (!overdue) refusals = 0;

    if (refused || (asked && now - asked_at > 1000 && !Keyboard_Status.System_Sleep_Mode)) {
        __disable_irq();
        if (!refused) Spi_Send_Recv_Flg = 0; /* there was no answer at all */
        Keyboard_Status.System_Work_Status = 0;
        __enable_irq();
        gpio_write_pin_high(ES_SDB_POWER_IO);
        User_Wakeup();
        asked = refused = false;
        asked_at        = now;
        refusals++;
    } else if (overdue && !asked && refusals < 3 && (!refusals || now - asked_at > 5000)) {
        /* After three refusals the module has to ask by itself. */
        __disable_irq();
        if (line_free() && app_2g4_buffer_empty() && !Keyboard_Status.System_Work_Status) {
            User_Sleep();
            Keyboard_Status.System_Work_Status = 1; /* from now on the timer interrupt asks the module */
            asked                              = true;
            asked_at                           = now;
        }
        __enable_irq();
    }
}

/* ------------------------------------------------------------------------------------------- the radio */

/* The wireless module passes no data of a program, neither to the keyboard nor back. What it does pass are the lamps of
 * the three locks and the keys. So Fidoo App talks with the lamps, and the keyboard answers with media codes that mean
 * nothing to a computer. docs/PROTOCOL.md describes both. */
#define PACKET 32
#define CODES 0x0110 /* the first of 64 numbers that the tables of USB leave free */
#define TAKEN 0x08   /* the change of the lamps belongs to a message */
#define HERE 0x3F    /* says without being asked that there is somebody to talk to */
#define FAST 2       /* the time between two looks at the lamps during a talk, in ticks of 2 ms */

static volatile bool    talking;  /* the lamps carry a message and say nothing about the locks */
static volatile uint8_t lit, locks; /* the lamps now, and as they were before the talk */
static bool             called;

static struct {
    uint32_t heard;             /* when the lamps changed last */
    uint16_t word;              /* two bytes travel as a number of six digits with the base seven */
    uint8_t  digits, count;
    uint8_t  lamps;             /* the last ones that were dealt with */
    bool     begun, open;
    uint8_t  bytes[2 + PACKET]; /* how many bytes, the bytes, their checksum */
} in;

static struct {
    uint16_t at, left;          /* the next bit, and how many codes are left */
    uint8_t  turn;
    uint8_t  bytes[4 + PACKET]; /* how many bytes, the place of the first, the bytes, the checksum, nothing */
} out;

/* Called from an interrupt with the lamps as the module tells them. Gives back the ones to show. */
uint8_t fidoo_lamps(uint8_t lamps) {
    if (!talking && ((lamps ^ lit) & 7) == 7 && Keyboard_Info.Key_Mode == QMK_2P4G_MODE) {
        locks   = lit;
        talking = true;
    }
    lit = lamps;
    return talking ? locks : lamps;
}

static void send_code(uint16_t code) {
    uint8_t report[] = {CON_REPORT_ID, code, code >> 8};
    User_bluetooth_send_keyboard(report, sizeof report);
}

static void understand(void) {
    const uint8_t length         = in.bytes[0];
    uint8_t       packet[PACKET] = {0};
    in.open                      = false;
    if (in.bytes[1 + length] != checksum(0x5A, in.bytes, 1 + length)) return; /* the app will ask again */
    memset(&in.bytes[1 + length], 0, PACKET - length);
    memcpy(packet, &in.bytes[1], length);
    raw_hid_receive(packet, PACKET);
}

/* Only that part of the answer travels which is not the same as in the question. */
void fidoo_radio_answer(const uint8_t *data, uint8_t length) {
    uint8_t first = 0, n = PACKET;
    if (!in.begun || length != PACKET) return;
    while (n && data[n - 1] == in.bytes[n]) n--;
    while (first < n && data[first] == in.bytes[1 + first]) first++;
    n -= first;
    out.bytes[0] = n;
    out.bytes[1] = first;
    memcpy(&out.bytes[2], data + first, n);
    out.bytes[2 + n] = checksum(0x5A, out.bytes, 2 + n);
    out.bytes[3 + n] = 0;
    out.at = out.turn = 0;
    out.left          = ((3 + n) * 8 + 4) / 5;
}

static void talk(uint32_t now) {
    static uint32_t gone;
    const bool here = Keyboard_Info.Key_Mode == QMK_2P4G_MODE && Keyboard_Status.System_Connect_Status == KB_MODE_CONNECT_OK && !Keyboard_Status.System_Work_Status;
    if (!here) {
        gone   = now;
        called = false;
    } else if (!called && now - gone > 300) {
        called = true;
        send_code(CODES + HERE);
        send_code(0);
    }

    if (!talking) return;
    if (!in.begun) {
        in.begun = true;
        in.open  = false;
        in.lamps = locks & 7;
        in.heard = now;
        out.left = 0;
    } else if (!here || now - in.heard > 1000) {
        in.begun     = false;
        Spi_Interval = SPI_DELAY_RF_TIME;
        talking      = false;
        return;
    }
    const uint8_t lamps = lit & 7, change = lamps ^ in.lamps;
    if (change) {
        in.lamps = lamps;
        in.heard = now;
        if (in.open) {
            in.word = in.word * 7 + change - 1;
            in.digits++;
        } else if (change == 7) {
            in.open = true;
            in.word = in.digits = in.count = 0;
        }
        send_code(CODES + lamps + (in.open ? TAKEN : 0));
        if (in.open && in.digits == 6) {
            in.bytes[in.count++] = in.word >> 8;
            in.bytes[in.count++] = in.word;
            in.word = in.digits = 0;
            if (!in.bytes[0] || in.bytes[0] > PACKET) in.open = false;
            else if (in.count >= 2 + in.bytes[0]) understand();
        }
    } else if (now - in.heard > 200) {
        in.open = false;
    }

    /* A few codes at a time, so that the keys do not have to wait behind a long answer. */
    while (out.left && (uint8_t)(app_2g4_data_rev + APP_2G4_BUF_CNT - app_2g4_data_send) % APP_2G4_BUF_CNT < 4) {
        const uint8_t *const bytes = &out.bytes[out.at / 8];
        out.turn ^= 0x20;
        send_code(CODES + out.turn + ((bytes[0] << 8 | bytes[1]) >> (11 - out.at % 8) & 0x1F));
        out.at += 5;
        in.heard = now;
        if (!--out.left) send_code(0);
    }

    Spi_Interval = out.left ? SPI_DELAY_RF_TIME : FAST;
}

/* ------------------------------------------------------------------------------------- the talk with the app */

#define CHANNEL 0x46
enum { HELLO = 1, STATE, SLEEP, TEXT, OWN, PICTURE, LOADER, LAYER, DIGEST };

#define TEXT_PART 27
#define PICTURE_PART 25

/* FNV-1a with 32 bits. */
#define DIGEST_START 0x811C9DC5
static uint32_t digest(uint32_t sum, const uint8_t *bytes, uint8_t size) {
    while (size--) sum = (sum ^ *bytes++) * 0x01000193;
    return sum;
}

static uint32_t digest_all(void (*read)(uint16_t offset, uint16_t size, uint8_t *data), uint16_t size) {
    uint32_t sum = DIGEST_START;
    for (uint16_t at = 0; at < size; at++) {
        uint8_t byte;
        read(at, 1, &byte);
        sum = digest(sum, &byte, 1);
    }
    return sum;
}

static uint32_t digest_drawings(void) {
    uint32_t sum = DIGEST_START;
    for (uint8_t slot = 0; slot < SLOTS; slot++) {
        if (drawn >> slot & 1) sum = digest(sum, slot == canvas_slot ? canvas.bytes : drawing(slot), PICTURE_SIZE);
    }
    return sum;
}

static bool tell_light(uint8_t channel, uint8_t id, uint8_t *v);
void        via_custom_value_command(uint8_t *data, uint8_t length); /* of QMK, but not in its header */

static bool tell(uint8_t id, uint8_t *v) {
    switch (id) {
        case HELLO: {
            const uint32_t size    = image_size();
            const uint8_t  hello[] = {
                2, 1, LIGHT_MODE_COUNT, LIGHT_LAMP_COUNT, LIGHT_MOTION_COUNT, SLOTS, FIDOO_YEAR, FIDOO_MONTH, FIDOO_DAY,
                /* for a look inside when something goes wrong */
                BASE >> 12, storable, size, size >> 8, size >> 16,
            };
            memcpy(v, hello, sizeof hello);
            return true;
        }
        case STATE:
            look_around();
            v[0] = facts.battery;
            v[1] = facts.charging;
            v[2] = facts.link;
            v[3] = drawn;
            v[4] = settings.dark;
            v[5] = settings.sleep;
            v[6] = Keyboard_Info.Mac_Win_Mode;
            return true;
        case SLEEP:
            v[0] = settings.dark;
            v[1] = settings.sleep;
            return true;
        case TEXT: {
            const uint8_t at = v[0] < settings.length ? v[0] : settings.length;
            uint8_t       n  = settings.length - at;
            if (n > TEXT_PART) n = TEXT_PART;
            if (n > v[1]) n = v[1];
            v[1] = n;
            memcpy(&v[2], &settings.text[at], n);
            return true;
        }
        case OWN:
            memcpy(v, settings.own, sizeof settings.own);
            return true;
        case PICTURE: {
            const uint8_t  slot = v[0], n = v[3];
            const uint16_t at = v[1] | v[2] << 8;
            if (slot >= SLOTS || n > PICTURE_PART || at + n > PICTURE_SIZE) return false;
            if (!(drawn >> slot & 1)) {
                v[3] = 0;
                return true;
            }
            memcpy(&v[4], (slot == canvas_slot ? canvas.bytes : drawing(slot)) + at, n);
            return true;
        }
        case DIGEST: {
            /* Reading everything takes long through the dongle. This tells the app whether its copy is still right. */
            const uint32_t sums[] = {
                digest_all(dynamic_keymap_get_buffer, DYNAMIC_KEYMAP_LAYER_COUNT * MATRIX_ROWS * MATRIX_COLS * 2),
                digest_all(dynamic_keymap_macro_get_buffer, dynamic_keymap_macro_get_buffer_size()),
                digest_drawings(),
            };
            memcpy(v, sums, sizeof sums);
            v += sizeof sums;
            for (uint8_t channel = id_qmk_rgb_matrix_channel; channel >= id_qmk_rgblight_channel; channel--) {
                for (uint8_t value = 1; value <= 4; value++) {
                    uint8_t request[PACKET] = {id_custom_get_value, channel, value};
                    if (!tell_light(channel, value, &request[3])) via_custom_value_command(request, PACKET);
                    *v++ = request[3];
                    if (value == 4) *v++ = request[4];
                }
            }
            return true;
        }
        default:
            return false;
    }
}

/* A part of a drawing. The keyboard shows it at once and saves it later. No bytes at all throw the drawing away. */
static bool change_picture(uint8_t slot, uint16_t at, uint8_t n, const uint8_t *bytes) {
    const bool on_show = settings.keys == FIRST_DRAWING + slot;
    if (slot >= SLOTS || n > PICTURE_PART || at + n > PICTURE_SIZE) return false;
    if (!n) {
        if (canvas_slot == slot) canvas_slot = NOTHING;
        if (canvas_slot == NOTHING) canvas_changed = false;
        if (drawn >> slot & 1) write_slot(slot, false);
        drawn &= ~(1 << slot);
        if (on_show) start_keys(0);
        return true;
    }
    open_canvas(slot);
    const uint8_t under = canvas.picture.under;
    const bool    known = drawn >> slot & 1;
    memcpy(&canvas.bytes[at], bytes, n);
    canvas_changed = true;
    drawn |= 1 << slot;
    if (on_show && (!known || under != canvas.picture.under)) start_keys(timer_read32());
    return true;
}

static bool change(uint8_t id, const uint8_t *v) {
    switch (id) {
        case SLEEP:
            settings.dark  = v[0];
            settings.sleep = v[1];
            return true;
        case TEXT:
            if (v[1] > TEXT_PART || v[0] + v[1] > LIGHT_TEXT) return false;
            for (uint8_t i = 0; i < v[1]; i++) {
                if (v[2 + i] >= LIGHT_GLYPHS) return false;
            }
            memcpy(&settings.text[v[0]], &v[2], v[1]);
            settings.length = v[0] + v[1];
            return true;
        case OWN:
            memcpy(settings.own, v, sizeof settings.own);
            return true;
        case PICTURE:
            return change_picture(v[0], v[1] | v[2] << 8, v[3], &v[4]);
        case LAYER:
            /* Which layer lies at the bottom, the one for Windows or the one for the Mac. The keyboard has a key for
             * it, but the user's own keymap may lack that. */
            if (v[0] > 1) return false;
            Keyboard_Info.Mac_Win_Mode = v[0];
            if (v[0]) {
                Keyboard_Info.Win_Lock = INIT_WIN_NLOCK;
                layer_on(1);
            } else {
                layer_off(1);
            }
            Save_Flash_Set();
            return true;
        case LOADER:
            /* The loader shows up as a drive on the cable, so without the cable it is a dead end. */
            if (memcmp(v, "LOAD", 4) || Keyboard_Info.Key_Mode != QMK_USB_MODE) return false;
            loader_due = true;
            save_soon(200);
            return true;
        default:
            return false;
    }
}

/* The effects of QMK's own two channels, where the numbers of Fidoo come on top of the factory's. */
static bool tell_light(uint8_t channel, uint8_t id, uint8_t *v) {
    const bool lamps = channel == id_qmk_rgblight_channel;
    if (!lamps && id == id_qmk_rgb_matrix_effect) {
        v[0] = keys_now();
    } else if (lamps && id == id_qmk_rgblight_effect) {
        v[0] = lamp_now();
    } else if (lamps && id == id_qmk_rgblight_effect_speed && settings.lamp != LAMP_FACTORY) {
        v[0] = settings.lamp_speed;
    } else {
        return false;
    }
    return true;
}

static bool change_light(uint8_t channel, uint8_t id, const uint8_t *v) {
    const bool lamps = channel == id_qmk_rgblight_channel;
    if (!lamps && id == id_qmk_rgb_matrix_effect) {
        choose_keys(v[0]);
    } else if (lamps && id == id_qmk_rgblight_effect) {
        choose_lamp(v[0]);
    } else if (lamps && id == id_qmk_rgblight_effect_speed && settings.lamp != LAMP_FACTORY) {
        settings.lamp_speed = v[0];
    } else {
        return false;
    }
    return true;
}

/* QMK asks here first. What is not answered goes to its own handlers. */
bool via_command_kb(uint8_t *data, uint8_t length) {
    const uint8_t channel = data[1], id = data[2];
    uint8_t      *v = &data[3];
    bool          done;

    if (data[0] != id_custom_set_value && data[0] != id_custom_get_value && data[0] != id_custom_save) return false;
    if (channel != CHANNEL && channel != id_qmk_rgblight_channel && channel != id_qmk_rgb_matrix_channel) return false;
    if (data[0] == id_custom_set_value) {
        touched = timer_read32(); /* whoever changes the light wants to see it */
        done    = channel == CHANNEL ? change(id, v) : change_light(channel, id, v);
    } else if (data[0] == id_custom_get_value) {
        done = channel == CHANNEL ? tell(id, v) : tell_light(channel, id, v);
    } else {
        if (channel != CHANNEL) Save_Flash_Set();
        save_soon(0);
        done = true;
    }
    if (!done) {
        if (channel != CHANNEL) return false;
        data[0] = id_unhandled;
    }
    raw_hid_send(data, length);
    return true;
}

/* -------------------------------------------------------------------------------------------- the round */

bool pre_process_record_kb(uint16_t keycode, keyrecord_t *record) {
    const keypos_t key = record->event.key;
    touched            = timer_read32();
    if (record->event.pressed && key.row < MATRIX_ROWS && key.col < MATRIX_COLS) {
        const uint8_t led = g_led_config.matrix_co[key.row][key.col];
        if (led < SPOT_COUNT) {
            light_press(&keys, &board, led);
            light_lamp_press(&lamp);
        }
    }
    return pre_process_record_user(keycode, record);
}

void housekeeping_task_kb(void) {
    const uint32_t now = timer_read32();
    talk(now);
    if (save_due && (int32_t)(now - save_at) >= 0) {
        save_due = false;
        eeconfig_force_flush_rgb_matrix();
        save_canvas();
        save_settings();
        if (loader_due) reset_keyboard();
    }
    rest(now);
}

/* Holding Esc while the cable is plugged in opens the loader. QMK would wipe the keymap on the way. */
void bootmagic_reset_eeprom(void) {}

/* 0.0.6 numbers its own keys in another order than 0.0.2 and this firmware. */
static uint16_t renumbered(uint16_t keycode) {
    const uint16_t n = keycode - USER_DEFINE_KEY;
    if (n < 8 || n > 22) return keycode;
    if (n < 10) return KC_NO; /* its two keys for sleep */
    if (n == 10) return RGB_RTOG;
    if (n == 11) return QMK_DEBOUNCE;
    return keycode - 2;
}

/* The factory's firmware keeps the keymap in the same place and the same form. Only the marks around it differ,
 * and QMK would clear everything because of them. */
static void adopt_keymap(void) {
    uint8_t mark[3];
    nvm_via_read_magic(&mark[0], &mark[1], &mark[2]);
    if (eeprom_read_word(EECONFIG_MAGIC) != 0xFEE6) return;
    if (mark[0] == 0x25 && mark[1] == 0x08 && mark[2] == 0x02) { /* 0.0.6 */
        for (uint16_t n = 0; n < DYNAMIC_KEYMAP_LAYER_COUNT * MATRIX_ROWS * MATRIX_COLS; n++) {
            const uint8_t layer = n / (MATRIX_ROWS * MATRIX_COLS), row = n / MATRIX_COLS % MATRIX_ROWS, col = n % MATRIX_COLS;
            nvm_dynamic_keymap_update_keycode(layer, row, col, renumbered(nvm_dynamic_keymap_read_keycode(layer, row, col)));
        }
    } else if (mark[0] != 0x24 || mark[1] != 0x11 || mark[2] != 0x07) { /* 0.0.2 */
        return;
    }

    const debug_config_t  debug  = {0};
    const keymap_config_t keymap = {.nkro = true, .oneshot_enable = true, .autocorrect_enable = true};
    eeconfig_update_debug(&debug);
    eeconfig_update_default_layer(1);
    eeconfig_update_keymap(&keymap);
    eeconfig_update_rgb_matrix_default();
    via_eeprom_set_valid(true);
    eeconfig_enable();
}

/* Runs before the clock of QMK does. */
void fidoo_start(void) {
    load();
    adopt_keymap();
    start_keys(settings.number);
    light_lamp_start(&lamp, settings.lamp, settings.number);
}

void fidoo_awake(void) {
    touched = timer_read32();
    asked = refused = overdue = unlit = false;
    talking = called = in.begun = false;
    out.left = 0;
}

/* Everything back to how it was in the beginning, only the drawings stay. */
void fidoo_forget(void) {
    const uint32_t number = settings.number;
    settings              = fresh;
    settings.number       = number;
    save_settings();
    start_keys(number);
    light_lamp_start(&lamp, settings.lamp, number);
}
