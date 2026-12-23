/* Fidoo firmware for the CIDOO QK61 V2: what the open QMK port of this keyboard lacks.
 *
 * - The modes of the light engine in light/, for the keys and for the indicator on the right.
 * - Drawings that the user paints key by key. They live in the flash memory.
 * - A channel for Fidoo App (0x46) next to the usual channels of VIA, see docs/PROTOCOL.md.
 * - The same requests through the 2.4 GHz dongle, so no cable is needed.
 * - The user's own times after which the lights go out and the keyboard falls asleep.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <stddef.h>
#include <string.h>

#include "common/rdmctmzt_common.h"
#include "eeconfig.h"
#include "eeprom.h"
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

/* Below the emulated EEPROM there is free flash memory; ten of its pages are used. All these addresses count
 * from the start of the flash memory, where the loader sits. The running program sees itself at 0 instead. */
#define STORE_PAGE 0x200u
#define DRAWINGS 0x1AA00u /* eight pages with a drawing each */
#define RECORDS 0x1BA00u  /* two pages with eight records of settings each */
#define STORE_END 0x1BE00u
#define RECORD_COUNT 16
#define SLOTS 8
#define SLOT_SIZE 256u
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
_Static_assert(PICTURE_SIZE <= SLOT_SIZE - 4, "a drawing and its seal fit into a slot");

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
static uint8_t drawn; /* a bit for every slot with a drawing in it */

#ifndef FIDOO_TEST
static const void *stored(uint32_t address) { return (const void *)(address - BASE); }

/* The program and, right behind it, the first values of its variables. */
static uint32_t image_size(void) {
    extern uint32_t __textdata_base__, __data_base__, __data_end__;
    return (uint32_t)&__textdata_base__ + ((uint32_t)&__data_end__ - (uint32_t)&__data_base__);
}
#endif

static uint8_t checksum(const void *from, uint16_t size) {
    const uint8_t *bytes = from;
    uint8_t        sum   = 0x5A;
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

static uint32_t slot_address(uint8_t slot) { return DRAWINGS + slot * STORE_PAGE; }

static uint8_t seal_of(const uint8_t *slot) { return checksum(slot, SLOT_SIZE - 1); }

static bool sealed(const uint8_t *slot) {
    return slot[SLOT_SIZE - 4] == (MARK & 0xFF) && slot[SLOT_SIZE - 3] == MARK >> 8 && slot[SLOT_SIZE - 1] == seal_of(slot);
}

static uint8_t check_of(const settings_t *s) { return checksum(&s->number, sizeof *s - offsetof(settings_t, number)); }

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

/* Puts the canvas into its slot, or empties the slot. */
static void write_slot(uint8_t slot, bool keep) {
    const uint32_t address = slot_address(slot);
    if (!storable) return;
    if (record_place == NOTHING) save_settings(); /* from a record the next start sees whose memory this is */
    if (keep) {
        canvas.bytes[SLOT_SIZE - 4] = MARK & 0xFF;
        canvas.bytes[SLOT_SIZE - 3] = MARK >> 8;
        canvas.bytes[SLOT_SIZE - 1] = seal_of(canvas.bytes);
        if (!memcmp(canvas.bytes, stored(address), SLOT_SIZE)) return;
    }
    settle();
    erase(address);
    if (keep) program(address, canvas.words, SLOT_SIZE);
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
        memcpy(canvas.bytes, stored(slot_address(slot)), SLOT_SIZE);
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
    if (record_place == NOTHING) {
        /* The first start. If these pages are not empty they belong to somebody else and are left alone. A record
         * whose writing was cut off is no stranger. */
        for (uint32_t page = DRAWINGS; page < STORE_END; page += STORE_PAGE) {
            if (!blank(page, STORE_PAGE) && *(const uint16_t *)stored(page) != MARK) storable = false;
        }
        return;
    }
    for (uint8_t slot = 0; slot < SLOTS; slot++) {
        if (sealed(stored(slot_address(slot)))) drawn |= 1 << slot;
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
    return slot == canvas_slot ? &canvas.picture : stored(slot_address(slot));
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

/* The module collects the packets that Fidoo App sends to the dongle. A mark in its status tells that there are
 * some; then they are fetched one by one. The answers go back the same way. */
#define FETCH 0x19
#define ANSWER 0x18
#define EMPTY 0xBB
#define PACKET 32
#define OUTBOX 2

static uint8_t           inbox[PACKET];
static volatile bool     inbox_full;
static uint8_t           outbox[OUTBOX][PACKET];
static volatile uint8_t  outbox_first, outbox_count;
static volatile bool     waiting;
static volatile uint16_t quiet;      /* ticks of 2 ms since the last packet */
static volatile bool     ours;       /* the frame on the way to the module is one of these */
static volatile uint8_t  unanswered; /* requests in a row that the module did not understand: it may be too old */

/* Runs every 2 ms, after the keys had their turn. */
void fidoo_radio(void) {
    static uint8_t since_answer, since_fetch, stuck;

    if (since_answer < 255) since_answer++;
    if (since_fetch < 255) since_fetch++;
    if (quiet < 1000) quiet++;
    if (quiet > 500) waiting = false;

    if (Spi_Send_Recv_Flg) {
        /* A frame that is never confirmed must not hold up the keys for ever. */
        if (ours && ++stuck > 100) {
            Spi_Send_Recv_Flg = 0;
            unanswered += 4;
            ours = waiting = false;
        }
        return;
    }
    stuck = 0;
    ours  = false;
    if (Keyboard_Info.Key_Mode != QMK_2P4G_MODE || Keyboard_Status.System_Work_Status) return;
    if (!line_free() || !app_2g4_buffer_empty()) return;
    if (Systick_Interval_Count + 2 >= Spi_Interval) return; /* the module's status is asked for next */

    if (outbox_count && since_answer >= 15) {
        g_es_spi_tx_buf[0] = USER_KEYBOARD_COMMAND;
        g_es_spi_tx_buf[1] = USER_KEYBOARD_LENGTH;
        g_es_spi_tx_buf[2] = ANSWER;
        memcpy((void *)&g_es_spi_tx_buf[3], outbox[outbox_first], PACKET);
        outbox_first = (outbox_first + 1) % OUTBOX;
        outbox_count--;
        since_answer      = 0;
        ours              = true;
        Spi_Send_Recv_Flg = 1;
        Send_Key_Type     = SPI_NACK;
        es_spi_send_recv_by_dma(USER_KEYBOARD_LENGTH, g_es_spi_rx_buf, g_es_spi_tx_buf);
        memset((void *)&g_es_spi_tx_buf[3], 0, PACKET); /* other requests fill in their first bytes only */
    } else if (waiting && !inbox_full && unanswered < 10 && since_fetch >= (quiet < 50 ? 2 : 10)) {
        since_fetch = 0;
        ours        = true;
        unanswered++;
        Spi_Ack_Send_Commad(FETCH);
    }
}

void fidoo_radio_waiting(void) {
    waiting = true;
    quiet   = 0;
}

void fidoo_radio_data(const uint8_t *data) {
    unanswered = 0;
    if (data[0] == EMPTY || inbox_full) return;
    memcpy(inbox, data, PACKET);
    __DMB();
    inbox_full = true;
    quiet      = 0;
}

void fidoo_radio_answer(const uint8_t *data, uint8_t length) {
    __disable_irq();
    if (outbox_count < OUTBOX && length == PACKET) {
        memcpy(outbox[(outbox_first + outbox_count) % OUTBOX], data, PACKET);
        outbox_count++;
    }
    __enable_irq();
}

/* ------------------------------------------------------------------------------------- the talk with the app */

#define CHANNEL 0x46
enum { HELLO = 1, STATE, SLEEP, TEXT, OWN, PICTURE, LOADER };

#define TEXT_PART 27
#define PICTURE_PART 25

static bool tell(uint8_t id, uint8_t *v) {
    switch (id) {
        case HELLO: {
            const uint32_t size    = image_size();
            const uint8_t  hello[] = {
                1, 1, LIGHT_MODE_COUNT, LIGHT_LAMP_COUNT, LIGHT_MOTION_COUNT, SLOTS, FIDOO_YEAR, FIDOO_MONTH, FIDOO_DAY,
                /* for a look inside when something goes wrong */
                BASE >> 12, storable, size, size >> 8, size >> 16, unanswered,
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
            memcpy(&v[4], (slot == canvas_slot ? canvas.bytes : (const uint8_t *)stored(slot_address(slot))) + at, n);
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
    if (inbox_full && outbox_count < OUTBOX) {
        uint8_t packet[PACKET];
        memcpy(packet, inbox, PACKET);
        __DMB();
        inbox_full = false;
        raw_hid_receive(packet, PACKET);
    }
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

/* The factory's firmware keeps the keymap in the same place and the same form. Only the marks around it differ,
 * and QMK would clear everything because of them. */
static void adopt_keymap(void) {
    uint8_t mark[3];
    nvm_via_read_magic(&mark[0], &mark[1], &mark[2]);
    if (eeprom_read_word(EECONFIG_MAGIC) != 0xFEE6 || mark[0] != 0x24 || mark[1] != 0x11 || mark[2] != 0x07) return;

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
    waiting = ours = inbox_full = false;
    outbox_count = unanswered = 0;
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
