/* Fidoo firmware for the CIDOO QK61 V2: the calls from the open QMK port into fidoo.c.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>
#include "action.h"

/* The day of this version. Fidoo App shows it. */
#define FIDOO_YEAR 26
#define FIDOO_MONTH 12
#define FIDOO_DAY 24

/* Starting, waking and the reset to the defaults. */
void fidoo_start(void);
void fidoo_awake(void);
void fidoo_forget(void);

/* Keys that switch the light. Returns false if there is nothing left to do for QMK. */
bool fidoo_record(uint16_t keycode, keyrecord_t *record);

/* Drawing. */
void fidoo_keys(uint8_t led_min, uint8_t led_max, bool first);
void fidoo_hide_keys(void);
bool fidoo_dark(void);

/* Sleep. Both are called from an interrupt. */
bool fidoo_may_sleep(void);
void fidoo_sleep_refused(void);

/* The line to the 2.4 GHz module. All but the last one are called from interrupts. */
void fidoo_radio(void);
void fidoo_radio_waiting(void);
void fidoo_radio_data(const uint8_t *data);
void fidoo_radio_answer(const uint8_t *data, uint8_t length);
