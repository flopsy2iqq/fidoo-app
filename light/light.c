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
    int      ticks = (s->now + passed) / 16 - s->now / 16;
    s->board       = board;
    s->facts       = facts;
    s->look        = look;
    s->now += passed;
    s->t += grown / 128;
    s->rest = grown % 128;
    s->busy = less(s->busy, ticks * (s->busy / 64 + 1));
    light_fade(s->touch, ticks * 5);
    if (s->mode < LIGHT_MODE_COUNT && modes[s->mode]->step) {
        const light_mode *m = modes[s->mode];
        for (ticks = m->every ? light_ticks(s->t, &s->next, m->every) : 1; ticks; ticks--) {
            m->step(s);
            s->fresh = 0;
        }
    }
}

void light_press(light_state *s, const light_board *board, uint8_t key) {
    if (key >= board->keys) return;
    s->board      = board;
    s->key        = key;
    s->pressed    = s->now;
    s->busy       = light_plus(s->busy, 24);
    s->touch[key] = 255;
    if (s->mode < LIGHT_MODE_COUNT && modes[s->mode]->press) modes[s->mode]->press(s, &board->spots[key], key);
}

uint8_t light_typist(light_state *s, const light_board *board) {
    if (s->mode == LIGHT_trainer && light_random(s) < 215) return (uint8_t)s->n[0];
    for (int tries = 0; tries < 40; tries++) {
        uint8_t i = light_pick(s, board->keys);
        spot    k = &board->spots[i];
        if (!k->half && k->from && k->to < board->cols - 1 && k->row && k->row < board->rows - 1) return i;
    }
    return 0;
}

/* The colours of a picture move. A colour turned by a third of the circle is the same colour with its parts
 * passed on, so everything in between can be mixed. */
static ink turned(ink c, int by) {
    for (; by >= 85; by -= 85) c = (c << 8 | c >> 16) & 0xFFFFFF;
    return light_mix(c, (c << 8 | c >> 16) & 0xFFFFFF, by * 3);
}

/* The key of the same row that lies `by` columns further, over the edge if need be. */
static int further(const light_state *s, spot k, int i, int by) {
    const light_board *b      = s->board;
    int                column = (k->from + by) % b->cols;
    for (int n = 0; n < b->keys; n++) {
        if (b->spots[n].row == k->row && b->spots[n].from <= column && b->spots[n].to >= column) return n;
    }
    return i;
}

/* The painted colour of a key in the middle of its movement. */
static ink drawn(const light_state *s, const light_picture *p, spot k, int i) {
    ink c = light_take(&p->keys[i]);
    int v = 255;
    switch (p->motion) {
        case LIGHT_MOTION_breath: v = 40 + bump(s->t / 16) * 5 / 6; break;
        case LIGHT_MOTION_twinkle: v = most(light_sharp(light_noise(s->t / 2, i * 313)), 40); break;
        case LIGHT_MOTION_wave: v = most(light_wave(k->x * 2 + k->y - s->t / 7), 30); break;
        case LIGHT_MOTION_shift: return turned(c, s->t / 24 & 255);
        case LIGHT_MOTION_press: v = most(s->touch[i], 30); break;
        case LIGHT_MOTION_reveal: {
            int past = s->t / 6 % 1024, at = light_hash(i, 61);
            v = light_clamp((past < 700 ? past - at : 742 - past + at / 2) * 6);
        }
    }
    return light_dim(c, v);
}

void light_key(light_state *s, const light_picture *picture, uint8_t key, light_rgb *out) {
    ink c = 0;
    if (key < s->board->keys) {
        spot k    = &s->board->spots[key];
        int  from = key;
        if (picture && picture->motion == LIGHT_MOTION_drift) from = further(s, k, key, s->t / 260 % s->board->cols);
        if (picture && (picture->painted[from / 8] >> (from % 8) & 1)) {
            c = drawn(s, picture, k, from);
        } else if (s->mode < LIGHT_MODE_COUNT) {
            c = modes[s->mode]->shade(s, k, key);
        }
    }
    light_give(out, light_dim(c, s->look.val));
}

uint16_t light_state_size(void) { return sizeof(light_state); }
uint16_t light_lamp_state_size(void) { return sizeof(light_lamp_state); }
