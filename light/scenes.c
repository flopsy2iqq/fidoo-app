/* Little scenes.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Windows go on and off in the houses, a television flickers here and there, cars pass below. */
static ink city(light_state *s, spot k, int i) {
    int last = s->board->rows - 1, what;
    if (k->row == last) {
        ink c = light_add(light_hsv(30, 200, 10), 36, 70, light_near(k, (int)(s->t / 9 % 460) - 120, k->y, 8));
        return light_add(c, 0, 255, light_near(k, 340 - (int)(s->t / 13 % 520), k->y, 8));
    }
    if (k->row < light_hash(k->from / 2, 17) % last) {
        return light_add(light_hsv(172, 235, 24 - k->row * 4), 34, 90, light_near(k, 196, 2, 12));
    }
    what = light_hash(i, (s->t + light_hash(i, 3) * 40) >> 13);
    if (what > 225) return light_hsv(150, 130, 60 + light_noise(s->t * 2, i * 300) / 2);
    if (what > 100) return light_hsv(24 + what / 24, 175, 120 + what / 3);
    return light_hsv(165, 120, 12);
}
const light_mode light_city = {city, 0, 0, 0};

/* The bars of a music player, with peaks that hang for a moment. cells: the bars, tints: the peaks. */
static void equaliser_step(light_state *s) {
    int beat = s->t / 2 & 255;
    for (int c = 0; c < s->board->cols; c++) {
        int level = light_sharp(light_noise(c * 260 + 99, s->t));
        if (c < 5) level = most(level / 3, 255 - beat - c * 30);
        s->cells[c] = level = most(s->cells[c] - 14, level);
        s->tints[c]         = most(s->tints[c] - 3, level);
    }
}
static ink equaliser(light_state *s, spot k, int i) {
    int rows = s->board->rows, high = rows - 1 - k->row, c = middle(k), turn = -high * 20;
    if (high && s->tints[c] * rows >> 8 == high) return light_hsv(s->look.hue + turn, s->look.sat / 2, 255);
    return light_chosen(s, turn, most(light_clamp(s->cells[c] * rows - high * 256), 6));
}
const light_mode light_equaliser = {equaliser, equaliser_step, 0, 25};

/* A dot draws the heartbeat across the keys, its line fades behind it. */
static ink cardio(light_state *s, spot k, int i) {
    static const int8_t points[17] = {0, 0, 0, -13, 0, 0, 7, -62, 18, 0, 0, 0, -15, -15, 0, 0, 0};
    int                 top = 99, low = 0, age = (int)(s->t / 8 % 288) - k->x;
    for (int step = -6; step <= 6; step += 4) {
        int p = (k->x + step) * 8 / 7 & 127, n = p / 8;
        int y = 48 + points[n] + ((points[n + 1] - points[n]) * (p & 7) >> 3);
        top   = least(top, y);
        low   = most(low, y);
    }
    if (age < 0) age += 288;
    if (k->y < top - 7 || k->y > low + 7) return light_chosen(s, 0, 5);
    return light_hsv(s->look.hue, age < 14 ? s->look.sat / 3 : s->look.sat, most(least(275 - age, 255), 8));
}
const light_mode light_cardio = {cardio, 0, 0, 0};

/* Red on the left and blue on the right flash in turns, twice each. */
static ink patrol(light_state *s, spot k, int i) {
    int  beat = s->t / 5 & 255;
    bool left = k->x < 112, mine = (beat < 128) == left;
    beat &= 63;
    return light_hsv(left ? 0 : 168, mine && beat < 6 ? 150 : 255, mine ? most(255 - beat * 4, 10) : 10);
}
const light_mode light_patrol = {patrol, 0, 0, 0};

/* Coloured bulbs go through their programmes: in turns, running, breathing, twinkling. */
static ink garland(light_state *s, spot k, int i) {
    static const uint8_t bulbs[5] = {0, 88, 28, 165, 215};
    int                  kind     = (k->from + k->row * 2) % 5, v;
    switch (s->t / 7000 % 4) {
        case 0: v = (kind + s->t / 700) & 1 ? 255 : 0; break;
        case 1: v = 255 - ((s->t / 5 - k->x * 2 - k->row * 40) & 255) * 2; break;
        case 2: v = bump(s->t / 9 + kind * 51); break;
        default: v = light_sharp(light_noise(s->t / 2, i * 313)); break;
    }
    return light_hsv(bulbs[kind], 240, most(v, 14));
}
const light_mode light_garland = {garland, 0, 0, 0};

/* A heart beats twice and rests. */
static ink heart(light_state *s, spot k, int i) {
    static const int8_t wide[6] = {36, 46, 32, 9, -30, -30};
    int                 p = s->t / 4 & 255, part = k->y / 16, side = bare(k->x - 112);
    int                 beat = p > 60 ? less(380, p * 3) : 255 - p * 3;
    int                 edge = wide[part] + ((wide[part + 1] - wide[part]) * (k->y & 15) >> 4) + beat / 24;
    if (side > edge || (k->y < 8 && side < 8)) return light_chosen(s, 0, beat / 10);
    return light_chosen(s, 0, 130 + beat / 8 * 3 + (edge - side) / 2);
}
const light_mode light_heart = {heart, 0, 0, 0};

/* Two eyes look about, blink and glance at the pressed keys.
 * n: where they look now, where they want to look, ticks until the next idea, the eyelids. */
static void gaze_step(light_state *s) {
    if (--s->n[4] <= 0) {
        s->n[2] = light_pick(s, 37) - 18;
        s->n[3] = light_pick(s, 25) - 12;
        s->n[4] = 25 + light_pick(s, 90);
        if (light_random(s) < 110) s->n[5] = 10;
    }
    s->n[0] += (s->n[2] * 16 - s->n[0]) / 4;
    s->n[1] += (s->n[3] * 16 - s->n[1]) / 4;
    if (s->n[5]) s->n[5]--;
}
static void gaze_press(light_state *s, spot k, int i) {
    s->n[2] = (k->x - 112) / 6;
    s->n[3] = (k->y - 32) * 3 / 8;
    s->n[4] = 45;
}
static ink gaze(light_state *s, spot k, int i) {
    int dx = k->x - (k->x < 112 ? 64 : 160), dy = k->y - 32, r;
    if (light_far(dx, dy * 5 / 4) > 42 || bare(dy) > (s->n[5] ? bare(s->n[5] - 5) * 7 : 35)) return light_chosen(s, 0, 6);
    r = light_far(dx - s->n[0] / 16, dy - s->n[1] / 16);
    if (r < 8) return 0;
    return r < 21 ? light_chosen(s, 0, 255) : light_hsv(28, 25, 130);
}
const light_mode light_gaze = {gaze, gaze_step, gaze_press, 25};

/* The user's text runs from right to left. n: the column at the left edge. */
static void ticker_step(light_state *s) { s->n[0] = (s->n[0] + 1) % (light_text_width(s->facts) + s->board->cols); }
static ink ticker(light_state *s, spot k, int i) {
    int row = k->row + 5 - s->board->rows, column = s->n[0] + middle(k) - s->board->cols;
    return light_chosen(s, 0, row >= 0 && column >= 0 && (light_text_column(s->facts, column) >> row & 1) ? 255 : 6);
}
const light_mode light_ticker = {ticker, ticker_step, 0, 150};

/* The picture of a broken television: snow, torn lines, colours that come apart. */
static ink glitch(light_state *s, spot k, int i) {
    int beat = s->t / 70 & 255;
    int snow = scale(light_hash(i, beat), 40 + bump(k->y * 2 - s->t / 12) / 3);
    if (light_hash(k->row, beat / 3) > 226) return light_hsv((k->from + beat) * 37, 255, 230);
    if (light_noise(s->t / 5, 40) > 165) return INK(snow, light_hash(i, beat - 1) / 4, light_hash(i, beat + 1) / 2);
    return snow * 0x010101u;
}
const light_mode light_glitch = {glitch, 0, 0, 0};

/* Rockets climb and burst. A dot is a rocket while it has a speed. Its hue also decides how high it gets. */
static void fireworks_step(light_state *s) {
    for (int n = 0; n < 4; n++) {
        light_dot *d = &s->dots[n];
        if (!d->life) {
            if (light_random(s) > 5) continue;
            d->x    = FINE(20 + light_pick(s, 185));
            d->y    = FINE(72);
            d->vy   = -34 - light_pick(s, 20);
            d->hue  = light_random(s);
            d->life = 255;
        } else if (d->vy) {
            light_fly(d);
            if (d->y < FINE(6) + d->hue * 4) d->vy = 0;
        } else {
            d->life = less(d->life, 5);
        }
    }
}
static ink fireworks(light_state *s, spot k, int i) {
    ink c = INK(0, 0, 3);
    for (int n = 0; n < 4; n++) {
        const light_dot *d = &s->dots[n];
        int              x = WHOLE(d->x), y = WHOLE(d->y), far, size, v;
        if (!d->life) continue;
        if (d->vy) {
            c = light_add(c, 30, 110, most(light_near(k, x, y, 18), light_near(k, x, y + 13, 18) / 3));
            continue;
        }
        far  = light_far(k->x - x, k->y - y);
        size = (255 - d->life) / 4;
        v    = scale(light_clamp(270 - bare(far - size) * 12), light_hash(i, d->hue) > 90 ? 255 : 70);
        if (d->life > 230) v = most(v, 255 - far * 7);
        c = light_add(c, d->hue + far / 3, size < 7 ? 60 : 235, scale(v, d->life));
    }
    return c;
}
const light_mode light_fireworks = {fireworks, fireworks_step, 0, 20};

/* A price wanders and draws its candles: green when it rose, red when it fell.
 * cells: the price at the borders of the columns, the last one still moves. n: steps since the last candle. */
static uint8_t market_walk(light_state *s, int price, int stride) {
    return light_clamp(price + light_pick(s, stride * 2 + 1) - stride + (128 - price) / 24);
}
static void market_step(light_state *s) {
    int cols = s->board->cols;
    if (s->fresh) {
        s->cells[0] = 128;
        for (int c = 0; c < cols; c++) s->cells[c + 1] = market_walk(s, s->cells[c], 60);
    }
    s->cells[cols] = market_walk(s, s->cells[cols], 24);
    if (++s->n[0] < 10) return;
    s->n[0] = 0;
    for (int c = 0; c < cols; c++) s->cells[c] = s->cells[c + 1];
}
static ink market(light_state *s, spot k, int i) {
    int c = middle(k), open = s->cells[c], shut = s->cells[c + 1];
    int away = most(62 - most(open, shut) / 4 - k->y, k->y - 62 + least(open, shut) / 4);
    return light_hsv(shut >= open ? 90 : 0, 250, away < 9 ? 255 : away < 20 ? 34 : 4);
}
const light_mode light_market = {market, market_step, 0, 90};
