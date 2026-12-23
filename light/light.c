/* The door to the engine: runs the chosen mode and lays the user's picture over it.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

#define LIGHT_ENTRY(name) &light_##name,
static const light_mode *const modes[LIGHT_MODE_COUNT] = {LIGHT_MODES(LIGHT_ENTRY)};

void light_start(light_state *s, uint8_t mode, uint32_t seed) {
    uint8_t *raw = (uint8_t *)s;
    for (uint16_t i = 0; i < sizeof *s; i++) raw[i] = 0;
    s->mode  = mode;
    s->seed  = seed | 1;
    s->key   = LIGHT_NO_KEY;
    s->fresh = 1;
}

void light_step(light_state *s, const light_board *board, const light_facts *facts, light_look look, uint16_t passed) {
    uint32_t grown = s->rest + (uint32_t)passed * (look.speed + 16);
    uint8_t  ticks = (uint8_t)((s->now + passed) / 16 - s->now / 16);
    s->board       = board;
    s->facts       = facts;
    s->look        = look;
    s->now += passed;
    s->t += grown / 128;
    s->rest = grown % 128;
    for (; ticks; ticks--) {
        s->busy = less(s->busy, s->busy / 64 + (s->busy > 0));
        for (uint8_t i = 0; i < board->keys; i++) s->touch[i] = less(s->touch[i], 5);
    }
    if (s->mode < LIGHT_MODE_COUNT && modes[s->mode]->step) modes[s->mode]->step(s);
    s->fresh = 0;
}

void light_press(light_state *s, const light_board *board, uint8_t key) {
    if (key >= board->keys) return;
    s->board      = board;
    s->key        = key;
    s->pressed    = s->now;
    s->busy       = plus(s->busy, 24);
    s->touch[key] = 255;
    if (s->mode < LIGHT_MODE_COUNT && modes[s->mode]->press) modes[s->mode]->press(s, &board->spots[key], key);
}

uint8_t light_typist(light_state *s, const light_board *board) {
    if (s->mode == LIGHT_trainer && light_random(s) < 215) return (uint8_t)s->n[0];
    for (uint8_t tries = 0; tries < 40; tries++) {
        uint8_t i = light_pick(s, board->keys);
        spot    k = &board->spots[i];
        if (!k->half && k->from && k->to < board->cols - 1 && k->row && k->row < board->rows - 1) return i;
    }
    return 0;
}

/* The colours of a picture move. A colour turned by a third of the circle is the same colour with its parts
 * passed on, so everything in between can be mixed. */
static light_rgb turned(light_rgb c, uint8_t by) {
    light_rgb next = {c.b, c.r, c.g}, last = {c.g, c.b, c.r};
    if (by < 85) return light_mix(c, next, by * 3);
    if (by < 170) return light_mix(next, last, (by - 85) * 3);
    return light_mix(last, c, (by - 170) * 3);
}

static bool painted(const light_picture *p, uint8_t i) { return p->painted[i / 8] >> (i % 8) & 1; }

/* The key of the same row that lies `by` columns further, over the edge if need be. */
static uint8_t further(const light_state *s, spot k, uint8_t i, uint8_t by) {
    uint8_t column = (k->from + by) % s->board->cols;
    for (uint8_t n = 0; n < s->board->keys; n++) {
        spot other = &s->board->spots[i];
        if (other->row == k->row && other->from <= column && other->to >= column) return i;
        i = i + 1 < s->board->keys ? i + 1 : 0;
    }
    return i;
}

static light_rgb drawn(const light_state *s, const light_picture *p, spot k, uint8_t i) {
    light_rgb c = p->keys[i];
    switch (p->motion) {
        case LIGHT_MOTION_breath: return light_dim(c, 40 + bump((uint8_t)(s->t / 16)) * 5 / 6);
        case LIGHT_MOTION_twinkle: return light_dim(c, most(light_sharp(light_noise(s->t / 2, i * 313)), 40));
        case LIGHT_MOTION_wave: return light_dim(c, most(light_wave((uint8_t)(k->x * 2 + k->y - s->t / 7)), 30));
        case LIGHT_MOTION_shift: return turned(c, (uint8_t)(s->t / 24));
        case LIGHT_MOTION_press: return light_dim(c, most(s->touch[i], 30));
        case LIGHT_MOTION_reveal: {
            uint16_t p1 = s->t / 6 % 1024;
            uint8_t  at = light_hash(i, 61);
            return light_dim(c, p1 < 700 ? clamp((p1 - at) * 6) : clamp(255 - (p1 - 700 - at / 2) * 6));
        }
        default: return c;
    }
}

void light_key(light_state *s, const light_picture *picture, uint8_t key, light_rgb *out) {
    light_rgb c = {0, 0, 0};
    if (key < s->board->keys) {
        spot    k    = &s->board->spots[key];
        uint8_t from = key;
        if (picture && picture->motion == LIGHT_MOTION_drift) from = further(s, k, key, s->t / 260 % s->board->cols);
        if (picture && painted(picture, from)) {
            c = drawn(s, picture, k, from);
        } else if (s->mode < LIGHT_MODE_COUNT) {
            c = modes[s->mode]->shade(s, k, key);
        }
    }
    *out = light_dim(c, s->look.val);
}

uint16_t light_state_size(void) { return sizeof(light_state); }
uint16_t light_lamp_state_size(void) { return sizeof(light_lamp_state); }
