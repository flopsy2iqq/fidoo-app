/* Abstract figures in motion.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Colours flow through one another like oil on water. */
static light_rgb plasma(light_state *s, spot k, uint8_t i) {
    uint8_t  a   = light_wave((uint8_t)(k->x + s->t / 11));
    uint8_t  b   = light_wave((uint8_t)(k->y * 3 - s->t / 17));
    uint8_t  c   = light_wave((uint8_t)(k->x / 2 + k->y * 2 + s->t / 23));
    uint8_t  d   = light_wave((uint8_t)(light_far(k->x - light_wave((uint8_t)(s->t / 61)), k->y * 2 - 64) * 2 - s->t / 13));
    uint16_t sum = a + b + c + d;
    return light_hsv((uint8_t)(sum / 3 + s->t / 90), 240, (uint8_t)(110 + light_wave((uint8_t)(sum / 2)) * 145 / 255));
}
const light_mode light_plasma = {plasma, 0, 0};

/* Slanted stripes of the chosen colour and its opposite run across. */
static light_rgb stripes(light_state *s, spot k, uint8_t i) {
    uint8_t p = (uint8_t)(k->x + k->y - s->t / 14);
    return light_hsv((uint8_t)(s->look.hue + (p & 128)), s->look.sat, light_sharp(bump((uint8_t)(p * 2))));
}
const light_mode light_stripes = {stripes, 0, 0};

/* Black and white squares trade places, and every time they come back in another colour. */
static light_rgb chess(light_state *s, spot k, uint8_t i) {
    uint32_t beat = s->t / 6;
    bool     odd  = ((k->from + k->to) / 2 + k->row) & 1;
    if (odd) beat += 128;
    return light_hsv((uint8_t)(s->look.hue + (beat >> 8) * 74 + (odd ? 37 : 0)), 235, light_sharp(bump((uint8_t)beat)));
}
const light_mode light_chess = {chess, 0, 0};

/* A new colour sweeps the old one away, every time from another side.
 * n: how the edge moves, how far it is. tints: the old and the new hue. */
static uint8_t wipe_place(const light_state *s, spot k, uint8_t i) {
    uint8_t out = light_far((k->x - 112) * 2, (k->y - 32) * 4);
    switch (s->n[0]) {
        case 0: return k->x;
        case 1: return 224 - k->x;
        case 2: return k->y * 7 / 2;
        case 3: return 224 - k->y * 7 / 2;
        case 4: return out;
        case 5: return 255 - out;
        case 6: return (uint8_t)((k->x + k->y * 2) * 5 / 8);
        default: return light_hash(i, s->tints[1]);
    }
}
static void wipe_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 16); ticks; ticks--) {
        s->n[1] += 4;
        if (s->fresh || s->n[1] > 420) {
            s->tints[0] = s->fresh ? s->look.hue : s->tints[1];
            s->tints[1] = s->tints[0] + 45 + light_pick(s, 130);
            s->n[0]     = (s->n[0] + 1 + light_pick(s, 7)) & 7;
            s->n[1]     = -20;
        }
    }
}
static light_rgb wipe(light_state *s, spot k, uint8_t i) {
    int16_t past = s->n[1] - wipe_place(s, k, i);
    if (past < 0) return light_hsv(s->tints[0], 235, 235);
    if (past < 26) return light_hsv(s->tints[1], (uint8_t)(past * 9), 255);
    return light_hsv(s->tints[1], 235, 235);
}
const light_mode light_wipe = {wipe, wipe_step, 0};

/* Thin beams swing from the edges and cross. dots: a point of the beam and its direction. */
static void lasers_step(light_state *s) {
    for (uint8_t n = 0; n < 4; n++) {
        light_dot *d    = &s->dots[n];
        bool       top  = n & 1;
        uint8_t    turn = (uint8_t)((top ? 64 : 192) + (light_wave((uint8_t)(s->t / (17 + n * 6) + n * 60)) - 128) * 2 / 5);
        d->x            = 28 + n * 56;
        d->y            = top ? -10 : 74;
        d->vx           = light_wave(turn + 64) - 128;
        d->vy           = light_wave(turn) - 128;
    }
}
static light_rgb lasers(light_state *s, spot k, uint8_t i) {
    static const uint8_t colours[4] = {92, 0, 165, 215};
    light_rgb            c          = {0, 0, 2};
    for (uint8_t n = 0; n < 4; n++) {
        const light_dot *d     = &s->dots[n];
        int32_t          cross = (int32_t)(k->x - d->x) * d->vy - (int32_t)(k->y - d->y) * d->vx;
        int16_t          aside = (int16_t)((cross < 0 ? -cross : cross) / 127) - k->half;
        c = light_sum(c, light_hsv(colours[n], aside < 4 ? 170 : 255, clamp(290 - most(clamp(aside), 1) * 26)));
    }
    return c;
}
const light_mode light_lasers = {lasers, lasers_step, 0};

/* A beam goes round, targets light up behind it and fade. */
static void radar_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 30); ticks; ticks--) {
        s->n[0] = (s->n[0] + 3) & 255;
        for (uint8_t n = 0; n < 4; n++) {
            light_dot *d = &s->dots[n];
            if (d->life < 4 && (s->fresh || light_random(s) < 9)) {
                d->x = light_pick(s, 224);
                d->y = 4 + light_pick(s, 56);
            }
            d->life = less(d->life, 3);
            if ((uint8_t)(s->n[0] - light_turn(d->x - 112, d->y - 32)) < 4) d->life = 255;
        }
    }
}
static light_rgb radar(light_state *s, spot k, uint8_t i) {
    uint8_t   behind = (uint8_t)(s->n[0] - light_turn(k->x - 112, k->y - 32));
    uint8_t   r      = light_far(k->x - 112, k->y - 32);
    uint8_t   ring   = (r % 40) < 12 ? 16 : 4;
    light_rgb c      = light_hsv(s->look.hue, s->look.sat, most(ring, clamp(210 - behind * 3)));
    for (uint8_t n = 0; n < 4; n++) {
        const light_dot *d = &s->dots[n];
        c                  = light_sum(c, light_hsv(s->look.hue, 40, scale(light_near(k, d->x, d->y, 17), d->life)));
    }
    return c;
}
const light_mode light_radar = {radar, radar_step, 0};

/* A vessel fills up to the brim, splashes and runs dry again. */
static light_rgb vessel(light_state *s, spot k, uint8_t i) {
    uint8_t p     = (uint8_t)(s->t / 55);
    uint8_t level = p < 150 ? (uint8_t)(p * 17 / 10) : p < 185 ? 255 : (uint8_t)((255 - p) * 18 / 5);
    int16_t top   = 68 - level * 66 / 255 + (light_wave((uint8_t)(k->x * 2 + s->t / 5)) - 128) / 22 +
                  (light_wave((uint8_t)(k->x * 3 - s->t / 7)) - 128) / 34;
    int16_t depth = k->y - top;
    if (depth < -6) {
        uint8_t drop = (uint8_t)(k->y * 2 - s->t / 2);
        bool    pour = p < 150 && bare(k->x - 112) < 9;
        return light_hsv(s->look.hue, s->look.sat, pour ? (uint8_t)(90 + drop / 3) : 5);
    }
    if (depth < 6) return light_hsv(s->look.hue, s->look.sat / 3, 255);
    return light_hsv((uint8_t)(s->look.hue + depth / 4), s->look.sat, (uint8_t)(95 + light_noise(k->x * 12, k->y * 14 + s->t / 5) / 3));
}
const light_mode light_vessel = {vessel, 0, 0};

/* Two strands wind round each other, joined by rungs. */
static light_rgb helix(light_state *s, spot k, uint8_t i) {
    uint8_t   turn = (uint8_t)(k->x * 8 / 7 + s->t / 11);
    int16_t   a    = (light_wave(turn) - 128) / 4;
    int16_t   y    = k->y - 32;
    bool      rung = turn % 32 < 14 && bare(y) < bare(a);
    light_rgb c    = light_hsv(0, 0, rung ? 40 : 3);
    for (uint8_t n = 0; n < 2; n++) {
        uint8_t deep = light_wave((uint8_t)(turn + 64 + n * 128));
        uint8_t v    = scale(clamp(290 - bare(y - (n ? -a : a)) * 16), 45 + deep * 210 / 255);
        c            = light_sum(c, light_hsv((uint8_t)(s->look.hue + n * 100), 235, v));
    }
    return c;
}
const light_mode light_helix = {helix, 0, 0};

/* The keys light up one by one, a second each, and after a minute they start again in another colour. */
static light_rgb minute(light_state *s, spot k, uint8_t i) {
    uint8_t second = (uint8_t)(s->now / 1000 % 60);
    uint8_t place  = (uint8_t)(i * 60u / s->board->keys);
    uint8_t hue    = (uint8_t)(s->look.hue + s->now / 60000 * 47 + place);
    if (place == second) return light_hsv(hue, 60, (uint8_t)(255 - s->now % 1000 / 6));
    return light_hsv(hue, 235, place < second ? 190 : 6);
}
const light_mode light_minute = {minute, 0, 0};
