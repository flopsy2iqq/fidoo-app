/* Abstract figures in motion.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Colours flow through one another like oil on water. */
static ink plasma(light_state *s, spot k, int i) {
    int sum = light_wave(k->x + s->t / 11) + light_wave(k->y * 3 - s->t / 17) + light_wave(k->x / 2 + k->y * 2 + s->t / 23) +
              light_wave(light_far(k->x - light_wave(s->t / 61), k->y * 2 - 64) * 2 - s->t / 13);
    return light_hsv(sum / 3 + s->t / 90, 240, 110 + scale(light_wave(sum / 2), 145));
}
const light_mode light_plasma = {plasma, 0, 0, 0};

/* Slanted stripes of the chosen colour and its opposite run across. */
static ink stripes(light_state *s, spot k, int i) {
    int p = k->x + k->y - s->t / 14;
    return light_chosen(s, p & 128, light_sharp(bump(p * 2)));
}
const light_mode light_stripes = {stripes, 0, 0, 0};

/* Black and white squares trade places, and every time they come back in another colour. */
static ink chess(light_state *s, spot k, int i) {
    int odd  = (middle(k) + k->row) & 1;
    int beat = s->t / 6 + odd * 128;
    return light_hsv(s->look.hue + (beat >> 8) * 74 + odd * 37, 235, light_sharp(bump(beat)));
}
const light_mode light_chess = {chess, 0, 0, 0};

/* A new colour sweeps the old one away, every time from another side.
 * n: how the edge moves, how far it is. tints: the old and the new hue. */
static void wipe_step(light_state *s) {
    s->n[1] += 4;
    if (!s->fresh && s->n[1] <= 420) return;
    s->tints[0] = s->fresh ? s->look.hue : s->tints[1];
    s->tints[1] = s->tints[0] + 45 + light_pick(s, 130);
    s->n[0]     = (s->n[0] + 1 + light_pick(s, 7)) & 7;
    s->n[1]     = -20;
}
static ink wipe(light_state *s, spot k, int i) {
    int past;
    switch (s->n[0] >> 1) {
        case 0: past = k->x; break;
        case 1: past = k->y * 7 / 2; break;
        case 2: past = light_far((k->x - 112) * 2, (k->y - 32) * 4); break;
        default: past = s->n[0] & 1 ? light_hash(i, s->tints[1]) : (k->x + k->y * 2) * 5 / 8;
    }
    past = s->n[1] - (s->n[0] & 1 ? 255 - past : past);
    return light_hsv(s->tints[past >= 0], past >= 0 && past < 26 ? past * 9 : 235, 240);
}
const light_mode light_wipe = {wipe, wipe_step, 0, 16};

/* Thin beams swing from the edges and cross. dots: a point of the beam and its direction. */
static void lasers_step(light_state *s) {
    for (int n = 0; n < 4; n++) {
        light_dot *d    = &s->dots[n];
        int        turn = light_swing(s->t / (17 + n * 6) + n * 60, 51) + (n & 1 ? 64 : 192);
        d->x            = 28 + n * 56;
        d->y            = n & 1 ? -10 : 74;
        d->vx           = light_swing(turn + 64, 128);
        d->vy           = light_swing(turn, 128);
    }
}
static ink lasers(light_state *s, spot k, int i) {
    static const uint8_t colours[4] = {92, 0, 165, 215};
    ink                  c          = INK(0, 0, 2);
    for (int n = 0; n < 4; n++) {
        const light_dot *d     = &s->dots[n];
        int              aside = (bare((k->x - d->x) * d->vy - (k->y - d->y) * d->vx) >> 7) - k->half;
        c = light_add(c, colours[n], aside < 4 ? 170 : 255, light_clamp(290 - most(aside, 1) * 26));
    }
    return c;
}
const light_mode light_lasers = {lasers, lasers_step, 0, 0};

/* A beam goes round, targets light up behind it and fade. */
static int behind_beam(const light_state *s, int x, int y) { return (s->n[0] - light_turn(x - 112, y - 32)) & 255; }
static void radar_step(light_state *s) {
    s->n[0] += 3;
    for (int n = 0; n < 4; n++) {
        light_dot *d = &s->dots[n];
        if (d->life < 4 && (s->fresh || light_random(s) < 9)) {
            d->x = light_pick(s, 224);
            d->y = 4 + light_pick(s, 56);
        }
        d->life = less(d->life, 3);
        if (behind_beam(s, d->x, d->y) < 4) d->life = 255;
    }
}
static ink radar(light_state *s, spot k, int i) {
    int ring = light_far(k->x - 112, k->y - 32) % 40 < 12 ? 16 : 4;
    ink c    = light_chosen(s, 0, most(ring, 210 - behind_beam(s, k->x, k->y) * 3));
    for (int n = 0; n < 4; n++) {
        const light_dot *d = &s->dots[n];
        c                  = light_add(c, s->look.hue, 40, scale(light_near(k, d->x, d->y, 17), d->life));
    }
    return c;
}
const light_mode light_radar = {radar, radar_step, 0, 30};

/* A vessel fills up to the brim, splashes and runs dry again. */
static ink vessel(light_state *s, spot k, int i) {
    int p     = s->t / 55 & 255;
    int level = p < 150 ? p * 17 / 10 : p < 185 ? 255 : (255 - p) * 18 / 5;
    int depth = k->y - 68 + scale(level, 66) - light_swing(k->x * 2 + s->t / 5, 6) - light_swing(k->x * 3 - s->t / 7, 4);
    if (depth < -6) return light_chosen(s, 0, p < 150 && bare(k->x - 112) < 9 ? 90 + ((k->y * 2 - s->t / 2) & 255) / 3 : 5);
    if (depth < 6) return light_hsv(s->look.hue, s->look.sat / 3, 255);
    return light_chosen(s, depth / 4, 95 + light_noise(k->x * 12, k->y * 14 + s->t / 5) / 3);
}
const light_mode light_vessel = {vessel, 0, 0, 0};

/* Two strands wind round each other, joined by rungs. */
static ink helix(light_state *s, spot k, int i) {
    int turn = k->x * 8 / 7 + s->t / 11, a = light_swing(turn, 32), y = k->y - 32;
    ink c    = light_hsv(0, 0, (turn & 31) < 14 && bare(y) < bare(a) ? 40 : 3);
    for (int n = 0; n < 2; n++, a = -a) {
        int deep = 45 + scale(light_wave(turn + 64 + n * 128), 210);
        c        = light_add(c, s->look.hue + n * 100, 235, scale(light_clamp(290 - bare(y - a) * 16), deep));
    }
    return c;
}
const light_mode light_helix = {helix, 0, 0, 0};

/* The keys light up one by one, a second each, and after a minute they start again in another colour. */
static ink minute(light_state *s, spot k, int i) {
    int second = s->now / 1000 % 60;
    int place  = i * 60 / s->board->keys;
    int hue    = s->look.hue + s->now / 60000 * 47 + place;
    if (place == second) return light_hsv(hue, 60, 255 - s->now % 1000 / 6);
    return light_hsv(hue, 235, place < second ? 190 : 6);
}
const light_mode light_minute = {minute, 0, 0, 0};
