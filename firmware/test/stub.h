/* Just enough of QMK, ChibiOS and the chip to run fidoo.c on a computer. The flash memory is an array that
 * refuses what the real one would not survive: writing outside the store of Fidoo or over old bytes.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* QMK */
typedef struct {
    uint8_t col, row;
} keypos_t;
typedef struct {
    struct {
        keypos_t key;
        bool     pressed;
    } event;
} keyrecord_t;
typedef struct {
    uint8_t h, s, v;
} hsv_t;
typedef struct {
    uint8_t r, g, b;
} rgb_led_t;
typedef struct {
    uint8_t enable;
} debug_config_t;
typedef struct {
    bool nkro, oneshot_enable, autocorrect_enable;
} keymap_config_t;
typedef struct {
    bool caps_lock;
} led_t;

#define MATRIX_ROWS 6
#define MATRIX_COLS 16
#define RGB_MATRIX_LED_COUNT 64
#define RGB_MATRIX_MAXIMUM_BRIGHTNESS 200
#define MOD_MASK_SHIFT 0x22
enum { RGB_MATRIX_CUSTOM_fidoo = 46, RGB_MATRIX_EFFECT_MAX };
enum {
    QK_RGB_MATRIX_MODE_NEXT = 1000,
    QK_RGB_MATRIX_MODE_PREVIOUS,
    QK_UNDERGLOW_MODE_NEXT,
    QK_UNDERGLOW_MODE_PREVIOUS,
    QK_RGB_MATRIX_TOGGLE,
    QK_RGB_MATRIX_ON,
    QK_RGB_MATRIX_OFF,
    QK_UNDERGLOW_TOGGLE,
    QK_CLEAR_EEPROM,
};
/* The factory's own keys, in the order of 0.0.2. */
#define KC_NO 0
#define USER_DEFINE_KEY 0x7E00
enum {
    RGB_RTOG = USER_DEFINE_KEY + 8,
    LOGO_TOG = USER_DEFINE_KEY + 10,
    LOGO_MOD,
    LOGO_RMOD,
    LOGO_SPI = USER_DEFINE_KEY + 19,
    LOGO_SPD,
    QMK_DEBOUNCE,
};
enum { id_custom_set_value = 7, id_custom_get_value, id_custom_save, id_unhandled = 0xFF };
enum { id_qmk_rgblight_channel = 2, id_qmk_rgb_matrix_channel };
enum { id_qmk_rgblight_brightness = 1, id_qmk_rgblight_effect, id_qmk_rgblight_effect_speed, id_qmk_rgblight_color };
enum { id_qmk_rgb_matrix_brightness = 1, id_qmk_rgb_matrix_effect, id_qmk_rgb_matrix_effect_speed, id_qmk_rgb_matrix_color };

extern const struct led_config {
    uint8_t matrix_co[MATRIX_ROWS][MATRIX_COLS];
} g_led_config;

uint32_t timer_read32(void);
uint32_t timer_elapsed32(uint32_t since);
uint8_t  get_mods(void);
led_t    host_keyboard_led_state(void);
bool     pre_process_record_user(uint16_t keycode, keyrecord_t *record);
bool     rgb_matrix_indicators_user(void);
uint8_t  rgb_matrix_is_enabled(void);
uint8_t  rgb_matrix_get_mode(void);
uint8_t  rgb_matrix_get_hue(void);
uint8_t  rgb_matrix_get_sat(void);
uint8_t  rgb_matrix_get_val(void);
uint8_t  rgb_matrix_get_speed(void);
hsv_t    rgb_matrix_get_hsv(void);
void     rgb_matrix_enable_noeeprom(void);
void     rgb_matrix_mode_noeeprom(uint8_t mode);
void     rgb_matrix_sethsv_noeeprom(uint16_t h, uint8_t s, uint8_t v);
void     rgb_matrix_set_color(int led, uint8_t r, uint8_t g, uint8_t b);
void     raw_hid_send(uint8_t *data, uint8_t length);
void     raw_hid_receive(uint8_t *data, uint8_t length);
void     reset_keyboard(void);

/* The settings of QMK */
#define DYNAMIC_KEYMAP_LAYER_COUNT 4
void     dynamic_keymap_get_buffer(uint16_t offset, uint16_t size, uint8_t *data);
uint16_t dynamic_keymap_macro_get_buffer_size(void);
void     dynamic_keymap_macro_get_buffer(uint16_t offset, uint16_t size, uint8_t *data);
void     via_custom_value_command(uint8_t *data, uint8_t length);
uint16_t nvm_dynamic_keymap_read_keycode(uint8_t layer, uint8_t row, uint8_t column);
void     nvm_dynamic_keymap_update_keycode(uint8_t layer, uint8_t row, uint8_t column, uint16_t keycode);
#define EECONFIG_MAGIC ((uint16_t *)0)
uint16_t eeprom_read_word(const uint16_t *address);
void     nvm_via_read_magic(uint8_t *a, uint8_t *b, uint8_t *c);
void     via_eeprom_set_valid(bool valid);
void     eeconfig_enable(void);
void     eeconfig_update_debug(const debug_config_t *debug);
void     eeconfig_update_default_layer(uint32_t layers);
void     eeconfig_update_keymap(const keymap_config_t *keymap);
void     eeconfig_update_rgb_matrix_default(void);
void     eeconfig_force_flush_rgb_matrix(void);

/* The keyboard's own code */
enum { QMK_BLE_MODE, QMK_2P4G_MODE, QMK_USB_MODE };
enum { KB_MODE_CONNECT_OK, KB_MODE_CONNECT_PAIR };
#define LOGO_LIGHT_MODE 5
#define LOGO_OFF_MODE 6
#define LOGO_ONLY_ON 1
#define LOGO_MAX_BRIGHTNESS 200
#define USER_KEYBOARD_LENGTH 64
#define CON_REPORT_ID 4
#define SPI_DELAY_RF_TIME 60
#define APP_2G4_BUF_CNT 20
#define ES_SPI_ACK_IO 4
#define ES_SDB_POWER_IO 3
typedef struct {
    uint8_t Key_Mode, Ble_Channel, Batt_Number, Nkro, Mac_Win_Mode, Win_Lock, Led_On_Off, Debounce_Delay, Logo_On_Off;
    uint8_t Logo_Mode, Logo_Colour, Logo_Saturation, Logo_Brightness, Logo_Speed, Logo_Only;
} Keyboard_Info_t;
typedef struct {
    uint8_t System_Work_Status, System_Work_Mode, System_Work_Channel, System_Connect_Status, System_Led_Status, System_Sleep_Mode;
} Keyboard_Status_t;
extern Keyboard_Info_t   Keyboard_Info;
extern Keyboard_Status_t Keyboard_Status;
extern bool              Init_Spi_Power_Up;
extern volatile uint8_t  Spi_Send_Recv_Flg;
extern uint8_t           Logo_Led_Count, es_stdby_pin_state;
extern uint16_t          Spi_Interval, Systick_Interval_Count;
extern volatile uint8_t  app_2g4_data_send, app_2g4_data_rev;
uint8_t app_2g4_buffer_empty(void);
void    User_bluetooth_send_keyboard(uint8_t *report, uint32_t length);
extern uint8_t g_es_spi_rx_buf[USER_KEYBOARD_LENGTH];
void    es_spi_send_recv_by_dma(uint32_t num, uint8_t *rx_buf, uint8_t *tx_buf);
#define INIT_WIN_NLOCK 0
void    layer_on(uint8_t layer);
void    layer_off(uint8_t layer);
void    Save_Flash_Set(void);
void    Logo_Init(void);
void    Logo_Mode_Show(void);
void    User_Sleep(void);
void    User_Wakeup(void);

/* The chip */
extern struct {
    uint32_t CHENSET;
} dma;
extern struct {
    uint32_t REMAP;
} syscfg;
#define DMA1 (&dma)
#define SYSCFG (&syscfg)
#define SYSCFG_REMAP_REALBASE_MSK 0xFF00u
#define SYSCFG_REMAP_REALBASE_POSS 8
#define __disable_irq() ((void)0)
#define __enable_irq() ((void)0)
#define __DMB() ((void)0)
#define gpio_write_pin_high(pin) ((void)(pin))
uint8_t gpio_read_pin(uint8_t pin);

typedef struct {
    uint32_t  SAddr, SAddrC;
    uint16_t  BCnt;
    uint32_t *pU32Buf;
} md_fc_ControlTypeDef;
void md_fc_unlock(void);
void md_fc_lock(void);
void md_fc_page_erase(md_fc_ControlTypeDef *job);
void md_fc_program(md_fc_ControlTypeDef *job);

const void *stored(uint32_t address);
uint32_t    image_size(void);
