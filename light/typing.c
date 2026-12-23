/* Modes that answer the keys.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* A spark flies from key to key and draws a line behind it.
 * cells: the line, tints: its colours. n: where the spark flies to, its colour, whether it is there. */
static void trail_press(light_state *s, spot k, uint8_t i) {
    if (!s->n[3]) {
        s->dots[0].x = FINE(k->x);
        s->dots[0].y = FINE(k->y);
    }
    s->n[0] = k->x;
    s->n[1] = k->y;
    s->n[2] += 17;
    s->n[3] = 1;
}
static void trail_step(light_state *s) {
    light_dot *d = &s->dots[0];
    for (uint8_t ticks = light_due(s, 12); ticks; ticks--) {
        int16_t dx = s->n[0] - WHOLE(d->x), dy = s->n[1] - WHOLE(d->y);
        uint8_t far = light_far(dx, dy), i;
        for (i = 0; i < s->board->keys; i++) s->cells[i] = less(s->cells[i], 2);
        if (!s->n[3]) continue;
        if (far > 11) {
            d->x += dx * 352 / far;
            d->y += dy * 352 / far;
        } else {
            d->x = FINE(s->n[0]);
            d->y = FINE(s->n[1]);
        }
        i           = light_nearest(s, WHOLE(d->x), WHOLE(d->y));
        s->cells[i] = 255;
        s->tints[i] = (uint8_t)s->n[2];
    }
}
static light_rgb trail(light_state *s, spot k, uint8_t i) {
    uint8_t v = s->cells[i];
    return light_hsv((uint8_t)(s->look.hue + s->tints[i]), v > 240 ? s->look.sat / 2 : s->look.sat, most(scale(v, v), 4));
}
const light_mode light_trail = {trail, trail_step, trail_press};

/* A pressed key catches fire, the fire spreads over the grass and leaves ashes that grow green again.
 * cells: the fire, tints: the ashes. */
static void wildfire_press(light_state *s, spot k, uint8_t i) {
    s->cells[i] = 255;
    s->tints[i] = 0;
}
static void wildfire_step(light_state *s) {
    uint8_t keys = s->board->keys;
    for (uint8_t ticks = light_due(s, 50); ticks; ticks--) {
        for (uint8_t i = 0; i < keys; i++) {
            spot    k = &s->board->spots[i], other;
            uint8_t j = light_pick(s, keys);
            s->tints[i] = less(s->tints[i], 3);
            if (!s->cells[i]) continue;
            s->cells[i] = less(s->cells[i], 8);
            if (!s->cells[i]) s->tints[i] = 255;
            other = &s->board->spots[j];
            if (s->cells[i] > 210 || s->cells[j] || s->tints[j]) continue;
            if (light_near(other, k->x, k->y, 1) > 231) s->cells[j] = 255;
        }
    }
}
static light_rgb wildfire(light_state *s, spot k, uint8_t i) {
    uint8_t fire = s->cells[i], ash = s->tints[i];
    if (fire) return light_glow(scale(most(fire, 70), 150 + light_noise(s->t * 2, i * 300) * 2 / 5), s->look.hue);
    if (ash > 200) return light_glow((ash - 200) * 3 / 2, s->look.hue);
    return light_hsv(88, 245, (200 - ash) / 7 + 3);
}
const light_mode light_wildfire = {wildfire, wildfire_step, wildfire_press};

/* Ice grows over the keys from the edges, and pressing melts it. cells: how thick it is. */
static void frost_press(light_state *s, spot k, uint8_t i) {
    for (uint8_t j = 0; j < s->board->keys; j++) {
        uint8_t near = light_near(&s->board->spots[j], k->x, k->y, 5);
        if (near) s->cells[j] = near > 130 ? 0 : s->cells[j] / 3;
    }
}
static void frost_step(light_state *s) {
    uint8_t keys = s->board->keys;
    for (uint8_t ticks = light_due(s, 50); ticks; ticks--) {
        for (uint8_t i = 0; i < keys; i++) {
            spot    k = &s->board->spots[i];
            uint8_t j = light_pick(s, keys);
            if (s->cells[i]) {
                if (s->cells[i] < 150 + light_hash(i, 8) * 2 / 5) s->cells[i] += 3;
            } else if (s->cells[j] > 90) {
                s->cells[i] = light_near(k, s->board->spots[j].x, s->board->spots[j].y, 1) > 232;
            } else if (k->from == 0 || k->to == s->board->cols - 1) {
                s->cells[i] = light_random(s) < 3;
            }
        }
    }
}
static light_rgb frost(light_state *s, spot k, uint8_t i) {
    uint8_t   ice   = s->cells[i];
    uint8_t   shine = light_noise(s->t / 5, i * 333) > 205 ? ice / 3 : 0;
    light_rgb c     = light_mix(light_hsv(168, 245, 26), light_hsv(142, 95, 215), ice);
    return light_sum(light_sum(c, (light_rgb){shine, shine, shine}), light_hsv(18, 245, s->touch[i]));
}
const light_mode light_frost = {frost, frost_step, frost_press};

/* Every pressed key takes the next colour and keeps it. cells: painted, tints: colours. n: the next one. */
static void palette_press(light_state *s, spot k, uint8_t i) {
    s->cells[i] = 1;
    s->tints[i] = (uint8_t)s->n[0];
    s->n[0] += 19;
}
static light_rgb palette(light_state *s, spot k, uint8_t i) {
    uint8_t touch = s->touch[i];
    if (!s->cells[i]) return light_hsv(s->look.hue, s->look.sat / 3, 7);
    return light_hsv((uint8_t)(s->look.hue + s->tints[i]), less(s->look.sat, touch / 2), 180 + touch / 4);
}
const light_mode light_palette = {palette, 0, palette_press};

/* A swarm gathers round the last key and flies about when nobody types. */
static void swarm_step(light_state *s) {
    bool    called = s->key != LIGHT_NO_KEY && s->now - s->pressed < 3500;
    int16_t x      = called ? s->board->spots[s->key].x : 112 + (light_wave((uint8_t)(s->t / 37)) - 128) * 3 / 4;
    int16_t y      = called ? s->board->spots[s->key].y : 32 + (light_wave((uint8_t)(s->t / 23)) - 128) / 5;
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
            light_dot *d = &s->dots[n];
            if (s->fresh) d->x = FINE(n * 17);
            d->vx += limit(x - WHOLE(d->x), 36) / 5 + light_pick(s, 15) - 7;
            d->vy += limit(y - WHOLE(d->y), 24) / 5 + light_pick(s, 11) - 5;
            d->vx -= d->vx / 14;
            d->vy -= d->vy / 9;
            d->x += d->vx;
            d->y += d->vy;
        }
    }
}
static light_rgb swarm(light_state *s, spot k, uint8_t i) {
    uint16_t sum = 0;
    uint8_t  v;
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) sum += light_near_dot(k, &s->dots[n], 16) / 2;
    v = clamp(sum);
    return light_hsv((uint8_t)(s->look.hue - v / 16), less(s->look.sat, v / 3), most(v, 5));
}
const light_mode light_swarm = {swarm, swarm_step, 0};

/* A key strikes a string: the note rises along its column over a row of black and white keys. */
static void piano_press(light_state *s, spot k, uint8_t i) {
    light_dot *d = &s->dots[s->n[0]++ % LIGHT_DOTS];
    d->x         = k->x;
    d->y         = FINE(70);
    d->hue       = (uint8_t)(k->x * 7 / 8);
    d->life      = 255;
}
static void piano_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
            s->dots[n].y -= s->dots[n].life ? 46 : 0;
            s->dots[n].life = less(s->dots[n].life, 4);
        }
    }
}
static light_rgb piano(light_state *s, spot k, uint8_t i) {
    uint8_t   low = s->board->rows - 1 - k->row, tone = k->from % 7;
    bool      black = low == 1 && tone != 2 && tone != 6;
    light_rgb c     = light_hsv(30, 40, low > 1 || black ? 3 : 46);
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d = &s->dots[n];
        int16_t          y = WHOLE(d->y);
        uint8_t          v;
        if (!d->life || bare(k->x - d->x) > 7 + k->half) continue;
        v = k->y < y - 8 ? 0 : k->y < y + 8 ? 255 : clamp(255 - (k->y - y) * 5);
        c = light_sum(c, light_hsv(d->hue, 235, scale(v, d->life)));
    }
    return c;
}
const light_mode light_piano = {piano, piano_step, piano_press};

/* A pressed key breaks and its pieces fly apart. */
static void shards_press(light_state *s, spot k, uint8_t i) {
    uint8_t turn = light_random(s);
    for (uint8_t n = 0; n < 7; n++) {
        light_dot *d = &s->dots[s->n[0]++ % LIGHT_DOTS];
        uint8_t    a = turn + n * 36;
        d->x         = FINE(k->x);
        d->y         = FINE(k->y);
        d->vx        = (light_wave(a + 64) - 128) * 3 / 4;
        d->vy        = (light_wave(a) - 128) / 2;
        d->hue       = light_pick(s, 44);
        d->life      = 255;
    }
}
static void shards_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
            light_dot *d = &s->dots[n];
            if (!d->life) continue;
            d->x += d->vx;
            d->y += d->vy;
            d->vx -= d->vx / 16;
            d->vy += 1;
            d->life = less(d->life, 6);
        }
    }
}
static light_rgb shards(light_state *s, spot k, uint8_t i) {
    uint8_t   touch = s->touch[i];
    light_rgb c     = light_hsv(s->look.hue, s->look.sat, 5);
    if (touch > 200) c = light_hsv(s->look.hue, 30, 255);
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d = &s->dots[n];
        if (d->life) c = light_sum(c, light_hsv((uint8_t)(s->look.hue + d->hue), s->look.sat, scale(light_near_dot(k, d, 17), d->life)));
    }
    return c;
}
const light_mode light_shards = {shards, shards_step, shards_press};

/* The faster one types, the further the scale lights up. n: the needle and the mark of the best speed. */
static void speedo_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        s->n[0] += limit(s->busy * 4 - s->n[0], 12);
        s->n[1] = s->n[0] > s->n[1] ? s->n[0] : s->n[1] - (s->n[1] > 0);
    }
}
static light_rgb speedo(light_state *s, spot k, uint8_t i) {
    int16_t needle = s->n[0] / 4, best = s->n[1] / 4;
    uint8_t hue = (uint8_t)(92 - k->x * 2 / 5);
    if (bare(k->x - best) < 8 + k->half && best > 8) return light_hsv(hue, 70, 220);
    return light_hsv(hue, 250, k->x - k->half < needle ? (uint8_t)(150 + light_near(k, needle, k->y, 5) * 2 / 5) : 12);
}
const light_mode light_speedo = {speedo, speedo_step, 0};

/* Every key comes back three times, wider and weaker. dots: hue is the key, x the time in 1/64 s. */
static void echo_press(light_state *s, spot k, uint8_t i) {
    light_dot *d = &s->dots[s->n[0]++ % LIGHT_DOTS];
    d->hue       = i;
    d->x         = (int16_t)(s->now >> 4);
    d->life      = 1;
}
static void echo_step(light_state *s) {
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        if ((uint16_t)((s->now >> 4) - (uint16_t)s->dots[n].x) > 250) s->dots[n].life = 0;
    }
}
static light_rgb echo(light_state *s, spot k, uint8_t i) {
    light_rgb c = light_hsv(s->look.hue, s->look.sat, 4);
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d    = &s->dots[n];
        uint16_t         past = (uint16_t)((s->now >> 4) - (uint16_t)d->x);
        spot             from = &s->board->spots[d->hue];
        uint8_t          turn = past / 38, v;
        if (!d->life || turn > 3 || past % 38 > 25) continue;
        v = light_near(k, from->x, from->y, 24 - turn * 6);
        v = scale(v, 255 - past % 38 * 10);
        c = light_sum(c, light_hsv((uint8_t)(s->look.hue + turn * 26), s->look.sat, scale(v, 255 - turn * 62)));
    }
    return c;
}
const light_mode light_echo = {echo, echo_step, echo_press};

/* A beam follows the keys and uncovers a bright picture under the dark. n: its place. */
static void spotlight_step(light_state *s) {
    bool    called = s->key != LIGHT_NO_KEY && s->now - s->pressed < 3000;
    int16_t x      = called ? s->board->spots[s->key].x : 112 + (light_wave((uint8_t)(s->t / 43)) - 128) * 3 / 4;
    int16_t y      = called ? s->board->spots[s->key].y : 32 + (light_wave((uint8_t)(s->t / 19)) - 128) / 5;
    if (s->fresh) s->n[0] = FINE(112);
    for (uint8_t ticks = light_due(s, 16); ticks; ticks--) {
        s->n[0] += (FINE(x) - s->n[0]) / 9;
        s->n[1] += (FINE(y) - s->n[1]) / 9;
    }
}
static light_rgb spotlight(light_state *s, spot k, uint8_t i) {
    uint8_t far  = light_far(k->x - WHOLE(s->n[0]), k->y - WHOLE(s->n[1]));
    uint8_t beam = clamp(640 - far * 17);
    return light_hsv((uint8_t)(k->x * 3 / 2 + k->y * 2 + s->t / 45), far < 12 ? 150 : 235, most(beam, 3));
}
const light_mode light_spotlight = {spotlight, spotlight_step, 0};

/* The hands fight for the keyboard: every key pushes the border away from its hand.
 * n: the border, ticks of the victory, the winner. */
static void duel_press(light_state *s, spot k, uint8_t i) {
    if (!s->n[1]) s->n[0] += k->x < 112 ? 9 : -9;
}
static void duel_step(light_state *s) {
    if (s->fresh) s->n[0] += 112;
    for (uint8_t ticks = light_due(s, 60); ticks; ticks--) {
        if (s->n[1] && !--s->n[1]) s->n[0] = 112;
        if (s->n[1]) continue;
        s->n[0] += limit(112 - s->n[0], ticks & 1);
        if (s->n[0] > 14 && s->n[0] < 210) continue;
        s->n[1] = 26;
        s->n[2] = s->n[0] > 112;
    }
}
static light_rgb duel(light_state *s, spot k, uint8_t i) {
    int16_t off  = k->x - s->n[0];
    bool    left = s->n[1] ? s->n[2] : off < 0;
    uint8_t hue  = s->look.hue + (left ? 0 : 128);
    if (s->n[1]) return light_hsv(hue, s->look.sat, bump((uint8_t)(s->n[1] * 32)));
    if (bare(off) < 8 + k->half) return light_hsv(40, 40, 160 + light_noise(s->t * 2, k->y * 40) / 3);
    return light_sum(light_hsv(hue, s->look.sat, 70 + clamp(110 - bare(off))), light_hsv(hue, 60, s->touch[i]));
}
const light_mode light_duel = {duel, duel_step, duel_press};

/* A key lights up: press it before it turns red. The top row counts the hits.
 * n: the wanted key, hits in a row, time left, whether the last key was right. */
static void trainer_next(light_state *s) {
    uint8_t old = (uint8_t)s->n[0];
    while (s->n[0] == old) s->n[0] = light_pick(s, s->board->keys);
    s->n[2] = 255;
}
static void trainer_press(light_state *s, spot k, uint8_t i) {
    s->n[3] = i == s->n[0];
    s->n[1] = s->n[3] ? s->n[1] + 1 : 0;
    if (s->n[3]) trainer_next(s);
}
static void trainer_step(light_state *s) {
    if (s->fresh && !s->n[2]) trainer_next(s);
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        if (--s->n[2] > 0) continue;
        s->n[1] = 0;
        trainer_next(s);
    }
}
static light_rgb trainer(light_state *s, spot k, uint8_t i) {
    light_rgb c = light_hsv(s->look.hue, s->look.sat, 6);
    if (i == s->n[0]) return light_hsv((uint8_t)(s->n[2] / 3), 250, 170 + light_wave((uint8_t)(s->t / 3)) / 3);
    if (k->row == 0 && k->from < s->n[1]) c = light_hsv(s->look.hue, s->look.sat, 90);
    return light_sum(c, light_hsv(s->n[3] ? 90 : 0, 255, s->touch[i]));
}
const light_mode light_trainer = {trainer, trainer_step, trainer_press};

/* A key knocks its neighbours over: both ways along the rows the keys fall one after another and turn
 * another colour. dots, the newest first: x is where a wave began, y how far it has come. n: the next hue. */
static int16_t domino_place(spot k) { return k->row * 224 + (k->row & 1 ? 224 - k->x : k->x); }
static void domino_press(light_state *s, spot k, uint8_t i) {
    for (uint8_t n = 7; n; n--) s->dots[n] = s->dots[n - 1];
    s->n[0] += 40;
    s->dots[0].x    = domino_place(k);
    s->dots[0].y    = 0;
    s->dots[0].hue  = (uint8_t)s->n[0];
    s->dots[0].life = 1;
}
static void domino_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 16); ticks; ticks--) {
        for (uint8_t n = 0; n < 8; n++) {
            if (s->dots[n].y < 1500) s->dots[n].y += 8;
        }
    }
}
static light_rgb domino(light_state *s, spot k, uint8_t i) {
    for (uint8_t n = 0; n < 8; n++) {
        const light_dot *d    = &s->dots[n];
        int16_t          past = d->y - bare(domino_place(k) - d->x);
        if (!d->life || past < 0) continue;
        return light_hsv((uint8_t)(s->look.hue + d->hue), past < 26 ? s->look.sat / 5 : s->look.sat, past < 26 ? 255 : 130);
    }
    return light_hsv(s->look.hue, s->look.sat, 130);
}
const light_mode light_domino = {domino, domino_step, domino_press};
