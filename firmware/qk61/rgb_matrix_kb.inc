// One effect for QMK, with all the modes and drawings of Fidoo behind it.
// SPDX-License-Identifier: GPL-2.0-or-later
RGB_MATRIX_EFFECT(fidoo)

#ifdef RGB_MATRIX_CUSTOM_EFFECT_IMPLS
#    include "fidoo.h"

static bool fidoo(effect_params_t *params) {
    RGB_MATRIX_USE_LIMITS(led_min, led_max);
    fidoo_keys(led_min, led_max, params->iter == 0);
    return rgb_matrix_check_finished_leds(led_max);
}
#endif
