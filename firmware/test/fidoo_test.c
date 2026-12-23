/* Runs fidoo.c on a keyboard made of a few variables.
 *
 * Every plug_in() is the time between plugging the cable in and pulling it out: a process of its own, so that all
 * variables start anew and only the flash memory stays.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

#include "stub.h"

#define expect(right) ((right) ? (void)0 : failed(#right, __FILE__, __LINE__))
static void failed(const char *what, const char *file, int line) {
    printf("%s:%d: %s\n", file, line, what);
    fflush(stdout);
    _exit(1);
}

/* ------------------------------------------------------------------------------------------ the flash memory */

#define FLASH_SIZE 0x20000
#define PROGRAM 0x8000 /* behind the loader */
#define STORE_FIRST 0x1B000
#define STORE_LAST 0x1BE00
#define TORN 77 /* how a process ends when the power fails */

static struct {
    _Alignas(8) uint8_t bytes[FLASH_SIZE];
    unsigned works;    /* how many pages were erased and pieces written */
    unsigned fails_at; /* the power fails in this work, 0 for never */
    unsigned erased[FLASH_SIZE / 0x200];
    uint32_t image;
    /* What the drawings should be, see storm(). */
    uint8_t versions[8], coming, slot;
} *flash;
static bool unlocked;

const void *stored(uint32_t address) {
    expect(address < FLASH_SIZE);
    return flash->bytes + address;
}
uint32_t image_size(void) { return flash->image; }
void     md_fc_unlock(void) { unlocked = true; }
void     md_fc_lock(void) { unlocked = false; }

static bool power_fails(void) { return ++flash->works == flash->fails_at; }

static void check_job(const md_fc_ControlTypeDef *job, uint32_t size) {
    expect(unlocked);
    expect(job->SAddrC == ~job->SAddr);
    expect(job->SAddr >= STORE_FIRST && job->SAddr + size <= STORE_LAST);
}

void md_fc_page_erase(md_fc_ControlTypeDef *job) {
    check_job(job, 0x200);
    expect(job->SAddr % 0x200 == 0);
    flash->erased[job->SAddr / 0x200]++;
    if (power_fails()) {
        /* Bits on their way from 0 to 1. */
        for (int i = 0; i < 0x200; i++) flash->bytes[job->SAddr + i] |= (uint8_t)rand();
        _exit(TORN);
    }
    memset(&flash->bytes[job->SAddr], 0xFF, 0x200);
}

void md_fc_program(md_fc_ControlTypeDef *job) {
    check_job(job, job->BCnt);
    expect(job->SAddr % 8 == 0 && job->BCnt % 8 == 0 && job->BCnt <= 64);
    for (int i = 0; i < job->BCnt; i++) expect(flash->bytes[job->SAddr + i] == 0xFF);
    if (power_fails()) {
        /* Eight bytes are written at a time, from the first to the last. */
        memcpy(&flash->bytes[job->SAddr], job->pU32Buf, rand() % (job->BCnt / 8) * 8);
        _exit(TORN);
    }
    memcpy(&flash->bytes[job->SAddr], job->pU32Buf, job->BCnt);
}

/* --------------------------------------------------------------------------------------- QMK and the keyboard */

static uint32_t now = 1000;
uint32_t        timer_read32(void) { return now; }
uint32_t        timer_elapsed32(uint32_t since) { return ++now - since; }

__typeof__(dma)    dma;
__typeof__(syscfg) syscfg = {PROGRAM >> 12 << 8};

Keyboard_Info_t   Keyboard_Info;
Keyboard_Status_t Keyboard_Status;
bool              Init_Spi_Power_Up;
volatile uint8_t  Spi_Send_Recv_Flg;
uint8_t           Logo_Led_Count, es_stdby_pin_state;
uint16_t          Spi_Interval = SPI_DELAY_RF_TIME, Systick_Interval_Count;
rgb_led_t         rgb_matrix_ws2812_array[RGB_MATRIX_LED_COUNT];

static bool powered = true;
static bool line_up; /* the module holds its line */
uint8_t     gpio_read_pin(uint8_t pin) { return pin == ES_SPI_ACK_IO && line_up; }
uint8_t     g_es_spi_rx_buf[USER_KEYBOARD_LENGTH];
static int  thrown_away;
void        es_spi_send_recv_by_dma(uint32_t num, uint8_t *rx_buf, uint8_t *tx_buf) {
    expect(num == USER_KEYBOARD_LENGTH && rx_buf == g_es_spi_rx_buf && line_up);
    line_up = false;
    thrown_away++;
}
void        User_Sleep(void) { powered = false; }
void        User_Wakeup(void) { powered = true; }
static int  factory_saves, factory_pictures;
void        Save_Flash_Set(void) { factory_saves++; }
static bool mac_layer;
void        layer_on(uint8_t layer) { mac_layer = layer == 1; }
void        layer_off(uint8_t layer) { mac_layer = mac_layer && layer != 1; }
void        Logo_Init(void) {}

static struct {
    uint8_t on, mode;
    hsv_t   hsv;
    uint8_t speed;
} matrix;
uint8_t rgb_matrix_is_enabled(void) { return matrix.on; }
uint8_t rgb_matrix_get_mode(void) { return matrix.mode; }
uint8_t rgb_matrix_get_hue(void) { return matrix.hsv.h; }
uint8_t rgb_matrix_get_sat(void) { return matrix.hsv.s; }
uint8_t rgb_matrix_get_val(void) { return matrix.hsv.v; }
uint8_t rgb_matrix_get_speed(void) { return matrix.speed; }
hsv_t   rgb_matrix_get_hsv(void) { return matrix.hsv; }
void    rgb_matrix_enable_noeeprom(void) { matrix.on = 1; }
void    rgb_matrix_mode_noeeprom(uint8_t mode) {
    expect(mode && mode < RGB_MATRIX_EFFECT_MAX);
    matrix.mode = mode;
}
void rgb_matrix_sethsv_noeeprom(uint16_t h, uint8_t s, uint8_t v) { matrix.hsv = (hsv_t){(uint8_t)h, s, v}; }
void rgb_matrix_set_color(int led, uint8_t r, uint8_t g, uint8_t b) {
    expect(led >= 0 && led < RGB_MATRIX_LED_COUNT);
    rgb_matrix_ws2812_array[led] = (rgb_led_t){r, g, b};
}
void Logo_Mode_Show(void) {
    factory_pictures++;
    for (int led = 61; led < 64; led++) rgb_matrix_set_color(led, 1, 2, 3);
}

static uint8_t mods;
uint8_t        get_mods(void) { return mods; }
led_t          host_keyboard_led_state(void) { return (led_t){false}; }
bool           pre_process_record_user(uint16_t keycode, keyrecord_t *record) { return true; }
bool           rgb_matrix_indicators_user(void) { return true; }
static bool    in_loader;
void           reset_keyboard(void) { in_loader = true; }

/* The settings of QMK: only what decides about the factory's keymap. */
static uint16_t magic   = 0xFEE3;
static uint8_t  mark[3] = {0x70, 1, 1};
static bool     adopted;
uint16_t        eeprom_read_word(const uint16_t *address) { return magic; }
void            nvm_via_read_magic(uint8_t *a, uint8_t *b, uint8_t *c) { *a = mark[0], *b = mark[1], *c = mark[2]; }
void            via_eeprom_set_valid(bool valid) { expect(valid); }
void            eeconfig_enable(void) { adopted = true; }
void            eeconfig_update_debug(const debug_config_t *debug) {}
void            eeconfig_update_default_layer(uint32_t layers) { expect(layers == 1); }
void            eeconfig_update_keymap(const keymap_config_t *keymap) { expect(keymap->nkro); }
void            eeconfig_update_rgb_matrix_default(void) {}
void            eeconfig_force_flush_rgb_matrix(void) {}
static uint16_t keymap[DYNAMIC_KEYMAP_LAYER_COUNT][MATRIX_ROWS][MATRIX_COLS];
uint16_t        nvm_dynamic_keymap_read_keycode(uint8_t layer, uint8_t row, uint8_t column) { return keymap[layer][row][column]; }
void            nvm_dynamic_keymap_update_keycode(uint8_t layer, uint8_t row, uint8_t column, uint16_t keycode) { keymap[layer][row][column] = keycode; }
void            dynamic_keymap_get_buffer(uint16_t offset, uint16_t size, uint8_t *data) {
    for (; size--; offset++) *data++ = (&keymap[0][0][0])[offset / 2] >> (offset % 2 ? 0 : 8);
}
static uint8_t macros[333];
uint16_t       dynamic_keymap_macro_get_buffer_size(void) { return sizeof macros; }
void           dynamic_keymap_macro_get_buffer(uint16_t offset, uint16_t size, uint8_t *data) {
    for (; size--; offset++) *data++ = offset < sizeof macros ? macros[offset] : 0;
}
void via_custom_value_command(uint8_t *data, uint8_t length) {
    expect(data[0] == id_custom_get_value);
    data[3] = data[1] * 16 + data[2];
    if (data[2] == 4) data[4] = 0xA0 + data[1];
}

#include "../qk61/fidoo.c"

const struct led_config g_led_config = {{{0, 1, 2, 3}, {14, 15, 16, 255}, {28}, {41}, {53, 54, 55}, {255}}};

/* --------------------------------------------------------------------------------------- the wireless module */

/* It tells the keyboard how the lamps are, and it takes one report of the keyboard in every tick. */
static struct {
    enum { SLEEPS, REFUSES } night;
    bool     deaf;
    uint8_t  lamps; /* as the computer wants them */
    uint8_t  ring[APP_2G4_BUF_CNT][3];
    uint16_t codes[8192];
    unsigned heard, read, looks, asked_to_sleep, keys;
} module;

volatile uint8_t app_2g4_data_send, app_2g4_data_rev;
uint8_t app_2g4_buffer_empty(void) { return app_2g4_data_rev == app_2g4_data_send; }
void User_bluetooth_send_keyboard(uint8_t *report, uint32_t length) {
    const uint8_t next = (app_2g4_data_rev + 1) % APP_2G4_BUF_CNT;
    expect(length == 3 && next != app_2g4_data_send); /* a full ring would lose keys */
    memcpy(module.ring[app_2g4_data_rev], report, 3);
    app_2g4_data_rev = next;
}

/* The timer interrupt of the port, every 2 ms. */
static void tick(void) {
    if (Keyboard_Info.Key_Mode != QMK_USB_MODE && !module.deaf && !Init_Spi_Power_Up) {
        if (Spi_Send_Recv_Flg && Keyboard_Status.System_Work_Status) { /* the module has dealt with the wish to sleep */
            Spi_Send_Recv_Flg = 0;
            if (module.night == SLEEPS) {
                Keyboard_Status.System_Sleep_Mode = 1;
            } else {
                Keyboard_Status.System_Work_Status = 0;
                fidoo_sleep_refused();
            }
        } else if (Keyboard_Status.System_Work_Status && !Keyboard_Status.System_Sleep_Mode) {
            Spi_Send_Recv_Flg = 1;
            module.asked_to_sleep++;
        } else if (!Keyboard_Status.System_Work_Status && fidoo_line() && !app_2g4_buffer_empty()) {
            const uint8_t *const report = module.ring[app_2g4_data_send];
            if (report[0] == CON_REPORT_ID) module.codes[module.heard++ % 8192] = report[1] | report[2] << 8;
            else expect(report[1] == (uint8_t)module.keys++);
            app_2g4_data_send = (app_2g4_data_send + 1) % APP_2G4_BUF_CNT;
        }
    } else if (Keyboard_Status.System_Work_Status && !Keyboard_Status.System_Sleep_Mode && !Spi_Send_Recv_Flg) {
        Spi_Send_Recv_Flg = 1;
        module.asked_to_sleep++;
    }
    if (++Systick_Interval_Count >= Spi_Interval) {
        Systick_Interval_Count = 0;
        if (!module.deaf && !Keyboard_Status.System_Work_Status && line_free()) {
            module.looks++;
            Keyboard_Status.System_Led_Status = fidoo_lamps(module.lamps);
        }
    }
}

/* ------------------------------------------------------------------------------------------ time and the user */

static void frame(void) {
    for (uint8_t part = 0; part < 5; part++) {
        if (matrix.on && matrix.mode == FIDOO) fidoo_keys(part * 13, part == 4 ? 64 : part * 13 + 13, part == 0);
    }
    if (!matrix.on) return;
    expect(rgb_matrix_indicators_kb());
    fidoo_hide_keys();
    fidoo_dark();
}

static void live(uint32_t ms) {
    while (ms--) {
        now++;
        if (now % 2 == 0) tick();
        if (now % 16 == 0) frame();
        housekeeping_task_kb();
    }
}

static void press(uint16_t keycode, uint8_t row, uint8_t col) {
    keyrecord_t record = {{{col, row}, true}};
    expect(pre_process_record_kb(keycode, &record));
    fidoo_record(keycode, &record);
    record.event.pressed = false;
    expect(pre_process_record_kb(keycode, &record));
    fidoo_record(keycode, &record);
}

static uint8_t answer[PACKET];
static int     answers;
void           raw_hid_send(uint8_t *data, uint8_t length) {
    expect(length == PACKET);
    if (Keyboard_Info.Key_Mode == QMK_2P4G_MODE) {
        fidoo_radio_answer(data, length);
        return;
    }
    memcpy(answer, data, length);
    answers++;
}
void raw_hid_receive(uint8_t *data, uint8_t length) {
    if (via_command_kb(data, length)) return;
    data[31] = 0x51; /* QMK's own handlers would answer here */
    raw_hid_send(data, length);
}

/* The app behind the dongle: it changes the lamps and listens for the codes, as src/lamps.rs does. */
static int next_code(uint32_t ms) {
    for (; ms--; live(1)) {
        while (module.read < module.heard) {
            const uint16_t code = module.codes[module.read++ % 8192];
            if (code >= CODES && code < CODES + 64) return code - CODES;
            expect(!code);
        }
    }
    return -1;
}
static bool show(uint8_t lamps, uint8_t taken) {
    module.lamps = lamps;
    return next_code(150) == lamps + taken;
}
static bool say(const uint8_t *bytes, uint8_t size) {
    uint8_t message[PACKET + 3] = {0};
    while (size && !bytes[size - 1]) size--;
    message[0] = size;
    memcpy(&message[1], bytes, size);
    message[1 + size] = checksum(0x5A, message, 1 + size);
    if (!show(module.lamps ^ 7, TAKEN)) return false;
    for (int i = 0; i < size + 2; i += 2) {
        const uint16_t word = message[i] << 8 | message[i + 1];
        for (int power = 16807; power; power /= 7) {
            if (!show(module.lamps ^ (word / power % 7 + 1), TAKEN)) return false;
        }
    }
    return true;
}
static bool listen(uint8_t *to) {
    uint32_t bits = 0;
    uint8_t  held = 0, turn = 0x20, count = 0, bytes[PACKET + 8] = {0};
    while (count < 2 || count < bytes[0] + 3) {
        const int code = next_code(700);
        if (code < 0) return false;
        expect((code & 0x20) == turn && count < sizeof bytes);
        turn ^= 0x20;
        bits = bits << 5 | (code & 0x1F);
        if ((held += 5) >= 8) bytes[count++] = bits >> (held -= 8);
    }
    expect(bytes[0] + bytes[1] <= PACKET && bytes[2 + bytes[0]] == checksum(0x5A, bytes, 2 + bytes[0]));
    memcpy(to + bytes[1], &bytes[2], bytes[0]);
    return true;
}

/* A request of the app and the answer to it, through the cable or through the dongle. */
static const uint8_t *ask(const uint8_t *bytes, size_t size) {
    uint8_t packet[PACKET] = {0};
    memcpy(packet, bytes, size);
    if (Keyboard_Info.Key_Mode == QMK_2P4G_MODE) {
        module.read = module.heard;
        expect(say(packet, PACKET));
        expect(listen(packet));
        memcpy(answer, packet, PACKET);
    } else {
        const int before = answers;
        raw_hid_receive(packet, PACKET);
        expect(answers == before + 1);
    }
    expect(answer[1] == bytes[1] && (size < 3 || answer[2] == bytes[2]));
    return answer;
}
#define ASK(...) ask((const uint8_t[]){__VA_ARGS__}, sizeof(const uint8_t[]){__VA_ARGS__})
#define GET 8, CHANNEL
#define SET 7, CHANNEL
#define DONE(reply) expect((reply)[0] != id_unhandled)
#define REFUSED(reply) expect((reply)[0] == id_unhandled)

/* A drawing that can be told from every other one. */
static uint8_t painted(uint8_t slot, uint8_t version, uint16_t at) {
    if (at == offsetof(light_picture, motion)) return slot % LIGHT_MOTION_COUNT;
    if (at == offsetof(light_picture, under)) return version % LIGHT_MODE_COUNT;
    return (uint8_t)(at * 7 + slot * 31 + version * 101);
}
static uint8_t part_at(uint16_t at) { return PICTURE_SIZE - at < PICTURE_PART ? PICTURE_SIZE - at : PICTURE_PART; }
static void    paint(uint8_t slot, uint8_t version) {
    for (uint16_t at = 0; at < PICTURE_SIZE; at += PICTURE_PART) {
        uint8_t request[PACKET] = {SET, PICTURE, slot, at & 0xFF, at >> 8, part_at(at)};
        for (int i = 0; i < request[6]; i++) request[7 + i] = painted(slot, version, at + i);
        DONE(ask(request, 7 + request[6]));
    }
}
/* The version of the drawing in a slot, 0 for none. Anything in between is a fault. */
static uint8_t look_at(uint8_t slot) {
    uint8_t all[PICTURE_SIZE];
    for (uint16_t at = 0; at < PICTURE_SIZE; at += PICTURE_PART) {
        const uint8_t  n     = part_at(at);
        const uint8_t *reply = ASK(GET, PICTURE, slot, at & 0xFF, at >> 8, n);
        DONE(reply);
        if (!reply[6]) {
            expect(!at);
            return 0;
        }
        expect(reply[6] == n);
        memcpy(all + at, reply + 7, n);
    }
    for (uint8_t version = 1; version < 200; version++) {
        uint16_t at = 0;
        while (at < PICTURE_SIZE && all[at] == painted(slot, version, at)) at++;
        if (at == PICTURE_SIZE) return version;
    }
    failed("a drawing is neither the old nor the new one", __FILE__, __LINE__);
    return 0;
}

/* --------------------------------------------------------------------------------------------------- the runs */

typedef void run(int n);

/* Returns false if the power failed on the way. */
static bool plug_in(run *body, int n) {
    int status;
    fflush(stdout); /* or the child prints the waiting lines once more */
    const pid_t child = fork();
    if (!child) {
        srand(n + 1);
        matrix             = (__typeof__(matrix)){1, FIDOO, {20, 250, 120}, 127};
        Keyboard_Info      = (Keyboard_Info_t){.Key_Mode = QMK_USB_MODE, .Ble_Channel = 1, .Batt_Number = 77, .Logo_Mode = 1, .Logo_Brightness = 200};
        es_stdby_pin_state = 1;
        Init_Spi_Power_Up  = true;
        fidoo_start();
        fidoo_awake();
        Init_Spi_Power_Up = false;
        live(20);
        body(n);
        fflush(stdout);
        _exit(0);
    }
    expect(waitpid(child, &status, 0) == child);
    if (!WIFEXITED(status) || (WEXITSTATUS(status) != 0 && WEXITSTATUS(status) != TORN)) _exit(1);
    return !WEXITSTATUS(status);
}

static void new_keyboard(void) {
    memset(flash, 0, sizeof *flash);
    memset(flash->bytes, 0xFF, sizeof flash->bytes);
    flash->image = 77000;
}

static void first_start(int n) {
    const uint8_t *r = ASK(GET, HELLO);
    DONE(r);
    expect(r[3] == 2 && r[4] == 1 && r[5] == 56 && r[6] == 22 && r[7] == 8 && r[8] == 8);
    expect(r[12] == PROGRAM >> 12 && r[13] == 1 && (r[14] | r[15] << 8 | r[16] << 16) == 77000 && r[17] == 0);
    r = ASK(GET, STATE);
    expect(r[3] == 77 && r[4] == 1 && r[5] == 0 && r[6] == 0 && r[7] == 3 && r[8] == 10 && r[9] == 0);
    Keyboard_Info.Win_Lock = 1;
    DONE(ASK(SET, LAYER, 1));
    expect(mac_layer && !Keyboard_Info.Win_Lock && factory_saves == 1 && ASK(GET, STATE)[9] == 1);
    expect(*ASK(SET, LAYER, 2) == id_unhandled && mac_layer);
    DONE(ASK(SET, LAYER, 0));
    expect(!mac_layer && factory_saves == 2 && ASK(GET, STATE)[9] == 0);
    r = ASK(GET, TEXT, 0, 27);
    expect(r[4] == 5 && r[5] == 6 && r[9] == 15);
    expect(ASK(8, 3, 2)[3] == FIRST_MODE + LIGHT_aurora);
    expect(ASK(8, 2, 2)[3] == FIRST_MODE + LIGHT_LAMP_charge);
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(!look_at(slot));
    expect(!flash->works);
}

static void nonsense_is_refused(int n) {
    REFUSED(ASK(GET, 0));
    REFUSED(ASK(GET, 99));
    REFUSED(ASK(SET, HELLO));
    REFUSED(ASK(SET, TEXT, 0, 28));
    REFUSED(ASK(SET, TEXT, LIGHT_TEXT, 1));
    REFUSED(ASK(SET, TEXT, 0, 1, LIGHT_GLYPHS));
    REFUSED(ASK(SET, PICTURE, 8, 0, 0, 1));
    REFUSED(ASK(SET, PICTURE, 0, PICTURE_SIZE & 0xFF, PICTURE_SIZE >> 8, 1));
    REFUSED(ASK(SET, PICTURE, 0, 0, 0, 26));
    REFUSED(ASK(GET, PICTURE, 255, 255, 255, 255));
    REFUSED(ASK(SET, LOADER, 'l', 'o', 'a', 'd'));
    /* what belongs to QMK goes there */
    expect(ASK(8, 3, 1)[31] == 0x51 && ASK(8, 2, 4)[31] == 0x51 && ASK(8, 0, 1)[31] == 0x51 && ASK(1, 0)[31] == 0x51);
    /* effects that do not exist change nothing */
    ASK(7, 3, 2, 99);
    ASK(7, 3, 2, FIRST_MODE + LIGHT_MODE_COUNT);
    ASK(7, 3, 2, FIRST_DRAWING + SLOTS);
    ASK(7, 2, 2, 50);
    expect(ASK(8, 3, 2)[3] == FIRST_MODE + LIGHT_aurora && ASK(8, 2, 2)[3] == FIRST_MODE + LIGHT_LAMP_charge);
}

/* All that the app can set, in a form that depends on n. */
static void set_all(int n) {
    DONE(ASK(SET, SLEEP, n % 60, n % 50 + 1));
    DONE(ASK(SET, TEXT, 0, 3, n % 85, n % 84, n % 83));
    DONE(ASK(SET, TEXT, 3, 2, 1, n % 7));
    DONE(ASK(SET, OWN, n, 2, 3, 4, 5, 6, 7, 8, n + 9));
    ASK(7, 3, 2, FIRST_MODE + n % LIGHT_MODE_COUNT);
    ASK(7, 2, 2, FIRST_MODE + n % LIGHT_LAMP_COUNT);
    ASK(7, 2, 3, n);
    ASK(9, CHANNEL);
    live(20);
}
static bool all_set(int n) {
    const uint8_t *r = ASK(GET, SLEEP);
    if (r[3] != n % 60 || r[4] != n % 50 + 1) return false;
    r = ASK(GET, TEXT, 0, 27);
    expect(r[4] == 5 && r[5] == n % 85 && r[6] == n % 84 && r[7] == n % 83 && r[8] == 1 && r[9] == n % 7);
    r = ASK(GET, OWN);
    expect(r[3] == (uint8_t)n && r[4] == 2 && r[11] == (uint8_t)(n + 9));
    expect(ASK(8, 3, 2)[3] == FIRST_MODE + n % LIGHT_MODE_COUNT);
    expect(ASK(8, 2, 2)[3] == FIRST_MODE + n % LIGHT_LAMP_COUNT);
    expect(ASK(8, 2, 3)[3] == (uint8_t)n);
    return true;
}
static void next_settings(int n) {
    if (n) expect(all_set(n - 1));
    set_all(n);
    expect(all_set(n));
    const unsigned works = flash->works;
    ASK(9, CHANNEL); /* nothing has changed, nothing is written */
    live(20);
    expect(flash->works == works);
}

static void just_set(int n) { set_all(n); }
static void after_a_cut(int n) {
    /* Either the last change is there or the one before. */
    expect(all_set(n) || all_set(n - 1));
    flash->fails_at = 0;
    set_all(n);
    expect(all_set(n));
}
static void after_the_first_cut(int n) {
    expect(ASK(GET, HELLO)[13] == 1);
    flash->fails_at = 0;
    set_all(5);
}
static void just_look(int n) { expect(all_set(n)); }

static void paint_all(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) paint(slot, slot + 1);
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(look_at(slot) == slot + 1);
    expect(ASK(GET, STATE)[6] == 0xFF);
    ASK(9, CHANNEL);
    live(20);
}
static void delete_two(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(look_at(slot) == slot + 1);
    ASK(7, 3, 2, FIRST_DRAWING + 3);
    live(100);
    DONE(ASK(SET, PICTURE, 3, 0, 0, 0));
    expect(ASK(GET, STATE)[6] == 0xF7);
    live(100);
    paint(2, 50);
    DONE(ASK(SET, PICTURE, 5, 0, 0, 0));
    DONE(ASK(SET, PICTURE, 5, 0, 0, 0));
    ASK(9, CHANNEL);
    live(20);
}
static void two_less(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(look_at(slot) == (slot == 3 || slot == 5 ? 0 : slot == 2 ? 50 : slot + 1));
    fidoo_forget();
    expect(ASK(GET, STATE)[6] == 0xD7);
    expect(ASK(8, 3, 2)[3] == FIRST_MODE + LIGHT_aurora);
}

static void repaint(int n) {
    paint(4, 60);
    ASK(9, CHANNEL);
    live(20);
}
static void after_a_torn_drawing(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) {
        const uint8_t version = look_at(slot);
        if (slot == 4) expect(version == 5 || version == 60);
        else expect(version == slot + 1);
    }
    flash->fails_at = 0;
    repaint(n);
    expect(look_at(4) == 60);
}

/* Two drawings share a page: one goes while the other is being painted. */
static void two_on_a_page(int n) {
    paint(6, 70);
    DONE(ASK(SET, PICTURE, 7, 0, 0, 0));
    expect(look_at(6) == 70 && !look_at(7));
    ASK(9, CHANNEL);
    live(20);
}
static void only_one_left(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(look_at(slot) == (slot == 6 ? 70 : slot == 7 ? 0 : slot + 1));
    DONE(ASK(SET, PICTURE, 6, 0, 0, 0));
}
static void none_left(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) expect(look_at(slot) == (slot < 6 ? slot + 1 : 0));
}

/* Drawings come and go while the power fails again and again, in the tidying of the next start too. A drawing is
 * always the last one or, if its saving was cut off, the one before. */
static void storm(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) {
        const uint8_t version = look_at(slot);
        if (slot == flash->slot && version == flash->coming) flash->versions[slot] = version;
        expect(version == flash->versions[slot]);
    }
    for (int turn = 0; turn < 3; turn++) {
        flash->slot   = rand() % SLOTS;
        flash->coming = rand() % 4 ? 1 + rand() % 190 : 0;
        if (flash->coming) paint(flash->slot, flash->coming);
        else DONE(ASK(SET, PICTURE, flash->slot, 0, 0, 0));
        ASK(9, CHANNEL);
        live(20);
        flash->versions[flash->slot] = flash->coming;
        flash->slot                  = NOTHING;
    }
}

/* The painted keys show their colours, the others the mode below. */
static void drawing_on_show(int n) {
    uint8_t request[PACKET] = {SET, PICTURE, 0, 0, 0, offsetof(light_picture, painted) + 1};
    request[7 + offsetof(light_picture, under)]   = LIGHT_NONE;
    request[7 + offsetof(light_picture, painted)] = 0x05;
    DONE(ask(request, 7 + request[6]));
    DONE(ASK(SET, PICTURE, 0, offsetof(light_picture, keys), 0, 9, 255, 0, 0, 0, 255, 0, 0, 0, 255));
    ASK(7, 3, 2, FIRST_DRAWING);
    expect(ASK(8, 3, 2)[3] == FIRST_DRAWING);
    live(50);
    const rgb_led_t *led = rgb_matrix_ws2812_array;
    expect(led[0].r > 100 && !led[0].g && !led[0].b);
    expect(!led[1].r && !led[1].g && !led[1].b); /* has a colour, but is not painted */
    expect(!led[2].r && !led[2].g && led[2].b > 100);
    expect(!led[3].r && !led[3].g && !led[3].b);
}

static void through_all(int n) {
    int seen[256] = {0}, stops = 0;
    paint(1, 9);
    paint(6, 9);
    const uint8_t start = ASK(8, 3, 2)[3];
    do {
        press(QK_RGB_MATRIX_MODE_NEXT, 0, 0);
        live(40);
        seen[ASK(8, 3, 2)[3]]++;
        stops++;
    } while (ASK(8, 3, 2)[3] != start);
    expect(stops == 45 + 56 + 2);
    for (int i = 0; i < 256; i++) expect(seen[i] <= 1);
    expect(seen[1] && seen[45] && seen[100] && seen[155] && seen[201] && seen[206] && !seen[0] && !seen[200]);
    mods = 2;
    press(QK_RGB_MATRIX_MODE_NEXT, 0, 0);
    mods = 0;
    press(QK_RGB_MATRIX_MODE_NEXT, 0, 0);
    expect(ASK(8, 3, 2)[3] == start);
    do {
        press(QK_RGB_MATRIX_MODE_PREVIOUS, 0, 0);
        stops--;
    } while (ASK(8, 3, 2)[3] != start);
    expect(!stops);

    const uint8_t first = ASK(8, 2, 2)[3];
    do {
        press(LOGO_MOD, 0, 0);
        live(40);
        stops++;
    } while (ASK(8, 2, 2)[3] != first);
    expect(stops == 5 + 22 + 1);
    expect(factory_pictures > 0);

    press(QK_RGB_MATRIX_TOGGLE, 0, 0);
    live(40);
    expect(!ASK(8, 3, 2)[3] && !ASK(8, 2, 2)[3]);
    for (int i = 0; i < SPOT_COUNT; i++) expect(!rgb_matrix_ws2812_array[i].r && !rgb_matrix_ws2812_array[i].g && !rgb_matrix_ws2812_array[i].b);
    press(QK_RGB_MATRIX_TOGGLE, 0, 0);
    expect(ASK(8, 3, 2)[3] == start && ASK(8, 2, 2)[3] == first);
    press(LOGO_TOG, 0, 0);
    expect(ASK(8, 3, 2)[3] == start && !ASK(8, 2, 2)[3]);
    press(LOGO_TOG, 0, 0);
    expect(ASK(8, 2, 2)[3] == first);
    expect(factory_saves > 0);

    /* 0 switches only the keys off, the indicator goes on */
    ASK(7, 3, 2, 0);
    live(40);
    expect(!ASK(8, 3, 2)[3] && ASK(8, 2, 2)[3] == first && matrix.on);
}

static void by_radio(int n) {
    Keyboard_Info.Key_Mode                = QMK_2P4G_MODE;
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_PAIR;
    es_stdby_pin_state                    = 0;
    module.lamps                          = 1;
    live(1000);
    expect(!module.heard);
    /* it says that it is there, once */
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    live(1000);
    expect(module.heard == 2 && module.codes[0] == CODES + HERE && !module.codes[1]);

    const uint32_t start = now;
    expect(ASK(GET, HELLO)[5] == 56);
    const uint32_t first = now - start;
    expect(ASK(GET, STATE)[5] == 1);
    set_all(33);
    expect(all_set(33));
    const uint32_t before = now;
    paint(6, 7);
    printf("through the dongle: %u ms for the first answer, %u ms for a drawing\n", first, now - before);
    expect(look_at(6) == 7);
    /* the loader needs the cable */
    REFUSED(ASK(SET, LOADER, 'L', 'O', 'A', 'D'));

    /* all that time the lamp of Caps Lock has shown the lock and not the talk */
    expect(Keyboard_Status.System_Led_Status == 1);
    module.lamps = 3;
    live(1300);
    expect(Keyboard_Status.System_Led_Status == 3 && Spi_Interval == SPI_DELAY_RF_TIME && !talking);
    const unsigned heard = module.heard, looks = module.looks;
    module.lamps = 1;
    live(12000);
    expect(module.heard == heard && module.looks - looks <= 101 && Keyboard_Status.System_Led_Status == 1);

    /* this is the example in docs/PROTOCOL.md, and the app has the same one */
    module.read = module.heard;
    static const uint8_t way[] = {6, 7, 6, 5, 7, 1, 6, 4, 5, 1, 3, 5, 1, 0, 2, 5, 1, 0, 3}, codes[] = {32, 8, 33, 18, 56, 11, 46, 12};
    settings.dark = 44, settings.sleep = 45;
    for (unsigned i = 0; i < sizeof way; i++) expect(show(way[i], TAKEN));
    for (unsigned i = 0; i < sizeof codes; i++) expect(next_code(100) == codes[i]);
    live(20);
    expect(!module.codes[module.heard - 1]);
}

/* Through the dongle the digests are the same as through the cable. */
static void digests(int n) {
    expect(digest(DIGEST_START, (const uint8_t *)"foobar", 6) == 0xBF9CF968); /* from the table of its authors */
    for (int i = 0; i < DYNAMIC_KEYMAP_LAYER_COUNT * MATRIX_ROWS * MATRIX_COLS; i++) (&keymap[0][0][0])[i] = rand();
    for (unsigned i = 0; i < sizeof macros; i++) macros[i] = rand();
    uint8_t first[PACKET], other[PACKET];
    memcpy(first, ASK(GET, DIGEST), PACKET);
    paint(3, 9);
    keymap[3][5][15] ^= 1;
    macros[332] ^= 1;
    memcpy(other, ASK(GET, DIGEST), PACKET);
    for (int i = 3; i < 15; i += 4) expect(memcmp(&first[i], &other[i], 4));
    /* channel 3 and then 2: brightness, effect, speed, colour */
    const uint8_t lights[] = {0x31, keys_now(), 0x33, 0x34, 0xA3, 0x21, lamp_now(), 0, 0x24, 0xA2};
    for (int i = 0; i < 10; i++) expect(i == 7 || other[15 + i] == lights[i]);
    Keyboard_Info.Key_Mode                = QMK_2P4G_MODE;
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    live(500);
    expect(!memcmp(other, ASK(GET, DIGEST), PACKET));
}

/* Somebody presses Caps Lock in the middle of a request, or the app is gone: the keyboard forgets it. */
static void cut_off(int n) {
    Keyboard_Info.Key_Mode                = QMK_2P4G_MODE;
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    settings.dark                         = 5;
    live(1000);
    uint8_t request[] = {SET, SLEEP, 1 + n % 100, 2, 0x55, 0x55};
    for (int turn = 0; turn < 30; turn++) {
        module.read = module.heard;
        module.lamps ^= 7;
        expect(next_code(150) == module.lamps + TAKEN);
        for (int i = rand() % 20; i > 0; i--) {
            module.lamps ^= 1 + rand() % 7;
            if (rand() % 4) live(rand() % 12);
        }
        live(turn % 3 ? 260 : 1500);
        expect(!in.open && settings.dark == 5);
    }
    DONE(ask(request, sizeof request));
    expect(settings.dark == 1 + n % 100);
}

/* Lamps gone mad, while the user types. Every key arrives, in its order, and afterwards all is as before. */
static void mad_lamps(int n) {
    Keyboard_Info.Key_Mode                = QMK_2P4G_MODE;
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    module.night                          = REFUSES;
    unsigned keys_sent = 0;
    for (int step = 0; step < 20000; step++) {
        if (rand() % 3) module.lamps = rand();
        if (!(rand() % 4)) User_bluetooth_send_keyboard((uint8_t[]){1, keys_sent++, 0}, 3);
        if (!(rand() % 500)) Keyboard_Info.Key_Mode = rand() % 3;
        if (!(rand() % 100)) Keyboard_Info.Key_Mode = QMK_2P4G_MODE;
        if (Keyboard_Info.Key_Mode == QMK_USB_MODE) app_2g4_data_send = app_2g4_data_rev, module.keys = keys_sent;
        live(4 + rand() % 12);
    }
    Keyboard_Info.Key_Mode = QMK_2P4G_MODE;
    module.lamps           = 5;
    live(2000);
    expect(module.keys == keys_sent && Keyboard_Status.System_Led_Status == 5 && !talking && Spi_Interval == SPI_DELAY_RF_TIME);
    DONE(ASK(GET, HELLO));
}

static void in_the_dark(int n) {
    Keyboard_Info.Key_Mode                = QMK_2P4G_MODE;
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    es_stdby_pin_state                    = 0;
    settings.dark                         = 1;
    settings.sleep                        = 2;
    live(59000);
    expect(!fidoo_dark() && !fidoo_may_sleep());
    live(2000);
    expect(fidoo_dark() && !fidoo_may_sleep() && powered);
    press(0, 0, 0);
    live(20);
    expect(!fidoo_dark());
    module.night = REFUSES;
    live(119000);
    expect(!module.asked_to_sleep && !fidoo_may_sleep());
    live(60000);
    expect(module.asked_to_sleep == 3 && powered && fidoo_may_sleep() && !Keyboard_Status.System_Work_Status);
    press(0, 0, 0);
    live(20);
    expect(!fidoo_dark() && !fidoo_may_sleep());
    module.night = SLEEPS;
    live(121000);
    expect(module.asked_to_sleep == 4 && !powered && Keyboard_Status.System_Sleep_Mode == 1);
    fidoo_awake();
    Keyboard_Status = (Keyboard_Status_t){0};
    powered         = true;
    live(1000);
    expect(powered && !fidoo_dark());

    /* never */
    settings.dark = settings.sleep = 0;
    module.night                   = REFUSES;
    live(400000);
    expect(module.asked_to_sleep == 4 && !fidoo_dark());

    /* at the charger the keyboard stays awake */
    settings.dark = settings.sleep = 1;
    es_stdby_pin_state             = 1;
    live(100000);
    expect(module.asked_to_sleep == 4 && !fidoo_dark() && !fidoo_may_sleep());

    /* without the computer it may always sleep */
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_PAIR;
    expect(fidoo_may_sleep());

    /* a module that says nothing at all */
    Keyboard_Status.System_Connect_Status = KB_MODE_CONNECT_OK;
    es_stdby_pin_state                    = 0;
    module.deaf                           = true;
    live(100000);
    expect(powered && !Spi_Send_Recv_Flg && !Keyboard_Status.System_Work_Status);
}

static void to_the_loader(int n) {
    DONE(ASK(SET, SLEEP, 44, 45));
    paint(7, 3);
    DONE(ASK(SET, LOADER, 'L', 'O', 'A', 'D'));
    expect(!in_loader);
    live(300);
    expect(in_loader);
}
static void saved_before_the_loader(int n) {
    const uint8_t *r = ASK(GET, SLEEP);
    expect(r[3] == 44 && r[4] == 45 && look_at(7) == 3);
}

static void from_the_factory(int n) {
    expect(!adopted);
    magic = 0xFEE6;
    adopt_keymap();
    expect(!adopted);
    for (uint16_t i = 0; i < 40; i++) keymap[3][i / 16][i % 16] = USER_DEFINE_KEY + i;
    keymap[0][0][0] = 0x29, keymap[1][5][15] = 0x5222;
    mark[0] = 0x24, mark[1] = 0x11, mark[2] = 0x07;
    adopt_keymap();
    expect(adopted && keymap[3][0][8] == USER_DEFINE_KEY + 8 && keymap[3][1][6] == USER_DEFINE_KEY + 22);
    /* 0.0.6 has another order: the two for sleep, the light, the debounce time, then the indicator. */
    adopted = false;
    mark[0] = 0x25, mark[1] = 0x08, mark[2] = 0x02;
    adopt_keymap();
    expect(adopted && keymap[0][0][0] == 0x29 && keymap[1][5][15] == 0x5222 && !keymap[2][0][0]);
    const uint16_t *own = &keymap[3][0][0];
    for (uint16_t i = 0; i < 8; i++) expect(own[i] == USER_DEFINE_KEY + i);
    expect(!own[8] && !own[9] && own[10] == RGB_RTOG && own[11] == QMK_DEBOUNCE);
    expect(own[12] == LOGO_TOG && own[13] == LOGO_MOD && own[14] == LOGO_RMOD && own[21] == LOGO_SPI && own[22] == LOGO_SPD);
    for (uint16_t i = 23; i < 40; i++) expect(own[i] == USER_DEFINE_KEY + i);
}

/* Somebody else's data, or an image that is too large: nothing is ever written, all the rest works. */
static void nothing_kept(int n) {
    expect(ASK(GET, HELLO)[13] == 0);
    set_all(12);
    expect(all_set(12));
    paint(1, 5);
    expect(look_at(1) == 5 && ASK(GET, STATE)[6] == 2);
    paint(2, 6);
    expect(look_at(2) == 6 && !look_at(1) && ASK(GET, STATE)[6] == 4);
    ASK(9, CHANNEL);
    live(4000);
    fidoo_forget();
    expect(!flash->works);
}

/* A year of nonsense. */
static void monkey(int n) {
    static const uint16_t codes[] = {QK_RGB_MATRIX_MODE_NEXT, QK_RGB_MATRIX_MODE_PREVIOUS, QK_RGB_MATRIX_TOGGLE, LOGO_TOG, LOGO_MOD, LOGO_RMOD, LOGO_SPI, LOGO_SPD, QK_CLEAR_EEPROM, 4, 5};
    static const uint8_t  channels[] = {2, 3, CHANNEL, CHANNEL, CHANNEL};
    module.night = REFUSES;
    for (int step = 0; step < 40000; step++) {
        const int what = rand() % 100;
        if (what < 70) {
            uint8_t packet[PACKET];
            for (int i = 0; i < PACKET; i++) packet[i] = rand();
            if (what < 65) packet[0] = 7 + rand() % 3;
            if (what < 60) packet[1] = channels[rand() % sizeof channels];
            if (what < 55) packet[2] = rand() % 8;
            if (packet[1] == CHANNEL && packet[2] == PICTURE && what < 50) {
                packet[3] %= SLOTS;
                packet[5] = 0;
                packet[6] %= PICTURE_PART + 1;
            }
            Keyboard_Info.Key_Mode = QMK_USB_MODE;
            const int before       = answers;
            raw_hid_receive(packet, PACKET);
            expect(answers == before + 1);
        } else if (what < 90) {
            press(codes[rand() % (sizeof codes / sizeof *codes)], rand() % 8, rand() % 18);
        } else if (what < 92) {
            matrix.hsv   = (hsv_t){rand(), rand(), rand()};
            matrix.speed = rand();
        } else if (what < 94) {
            Keyboard_Info.Key_Mode    = rand() % 3;
            Keyboard_Info.Batt_Number = rand() % 101;
            Keyboard_Info.Win_Lock    = rand() % 2;
            es_stdby_pin_state        = rand() % 3;
        } else {
            live(rand() % 200);
        }
    }
}
static void after_the_monkey(int n) {
    for (uint8_t slot = 0; slot < SLOTS; slot++) DONE(ASK(GET, PICTURE, slot, 0, 0, 1));
    set_all(1);
    expect(all_set(1));
}

/* An edge of the line is lost, or an answer stays in the module, or both: after a moment the keys go out again. */
static void stuck_line(int number) {
    Keyboard_Info.Key_Mode = QMK_2P4G_MODE;
    live(1000);
    for (int n = 0; n < 5; n++) {
        const unsigned heard  = module.heard;
        const int      thrown = thrown_away;
        line_up           = number > 0;
        Spi_Send_Recv_Flg = number != 1;
        send_code(5);
        live(150);
        expect(module.heard == heard);
        live(60);
        expect(module.heard == heard + 1 && line_free() && thrown_away == thrown + (number > 0));
        live(100);
        expect(module.heard == heard + 1 && thrown_away == thrown + (number > 0));
    }
}

int main(void) {
    flash = mmap(NULL, sizeof *flash, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    expect(flash != MAP_FAILED);

    new_keyboard();
    plug_in(first_start, 0);
    plug_in(nonsense_is_refused, 0);
    for (int n = 0; n < 60; n++) plug_in(next_settings, n);
    puts("settings: 60 restarts");

    /* The power fails in every single work on the flash memory, all the way round the ring. */
    new_keyboard();
    plug_in(just_set, 0);
    for (int n = 1; n < 120; n++) {
        flash->fails_at = flash->works + 1 + n % 2;
        plug_in(just_set, n);
        plug_in(after_a_cut, n);
    }
    for (int n = 1; n < 8; n++) {
        new_keyboard();
        flash->fails_at = 1;
        expect(!plug_in(just_set, n));
        plug_in(after_the_first_cut, n);
        plug_in(just_look, 5);
    }
    puts("settings: 126 power cuts");

    new_keyboard();
    plug_in(paint_all, 0);
    plug_in(delete_two, 0);
    plug_in(two_less, 0);
    new_keyboard();
    plug_in(paint_all, 0);
    plug_in(two_on_a_page, 0);
    plug_in(only_one_left, 0);
    plug_in(none_left, 0);
    /* Eight pieces are written and a page is erased. */
    for (int n = 0; n < 45; n++) {
        new_keyboard();
        plug_in(paint_all, 0);
        flash->fails_at = flash->works + 1 + n % 9;
        expect(!plug_in(repaint, n));
        plug_in(after_a_torn_drawing, n);
    }
    new_keyboard();
    flash->slot = NOTHING;
    int cuts = 0;
    for (int n = 0; n < 600; n++) {
        srand(n);
        flash->fails_at = n % 5 ? flash->works + 1 + rand() % 26 : 0;
        cuts += !plug_in(storm, n);
    }
    for (int page = 0; page < 5; page++) expect(flash->erased[STORE_FIRST / 0x200 + page] > 50);
    printf("drawings: %d power cuts\n", 45 + cuts);

    new_keyboard();
    plug_in(drawing_on_show, 0);
    plug_in(through_all, 0);
    plug_in(by_radio, 0);
    plug_in(digests, 0);
    for (int n = 0; n < 3; n++) plug_in(stuck_line, n);
    for (int n = 0; n < 8; n++) plug_in(cut_off, n);
    for (int n = 0; n < 4; n++) plug_in(mad_lamps, n);
    plug_in(in_the_dark, 0);
    new_keyboard();
    plug_in(to_the_loader, 0);
    plug_in(saved_before_the_loader, 0);
    plug_in(from_the_factory, 0);

    new_keyboard();
    flash->image = STORE_FIRST - PROGRAM + 1;
    plug_in(nothing_kept, 0);
    puts("no room: nothing is written");

    /* The loader leaves things behind the program: on the first start, and when a newer version comes in. */
    for (int n = 0; n < 40; n++) {
        new_keyboard();
        srand(n);
        if (n % 2) {
            plug_in(paint_all, 0);
            plug_in(just_set, 3);
        }
        const uint32_t end = STORE_FIRST + (n % 2 ? 0x600 : 1 + rand() % (STORE_LAST - STORE_FIRST));
        for (uint32_t at = STORE_FIRST; at < end; at++) flash->bytes[at] = n % 4 < 2 ? rand() : 0;
        if (n % 2) plug_in(just_look, 3);
        plug_in(paint_all, 0);
        plug_in(just_set, 7);
        plug_in(after_a_torn_drawing, n);
        plug_in(just_look, 7);
    }
    puts("what the loader leaves behind makes room");

    new_keyboard();
    for (int n = 0; n < 12; n++) {
        flash->fails_at = n % 3 == 2 ? flash->works + 1 + n * 40 : 0;
        plug_in(monkey, n);
        flash->fails_at = 0;
        plug_in(after_the_monkey, n);
    }
    printf("nonsense: %u works on the flash memory\n", flash->works);
    puts("all right");
    return 0;
}
