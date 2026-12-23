/* Little scenes.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Windows go on and off in the houses, a television flickers here and there, cars pass below. */
static light_rgb city(light_state *s, spot k, uint8_t i) {
    uint8_t last = s->board->rows - 1;
    uint8_t roof = light_hash(k->from / 2, 17) % last;
    if (k->row == last) {
        light_rgb there = light_hsv(36, 70, light_near(k, (int16_t)(s->t / 9 % 460) - 120, k->y, 8));
        light_rgb back  = light_hsv(0, 255, light_near(k, 340 - (int16_t)(s->t / 13 % 520), k->y, 8));
        return light_sum(light_hsv(30, 200, 10), light_sum(there, back));
    }
    if (k->row >= roof) {
        uint8_t turn = (uint8_t)((s->t + light_hash(i, 3) * 40) >> 13);
        uint8_t what = light_hash(i, turn);
        if (what > 225) return light_hsv(150, 130, 60 + light_noise(s->t * 2, i * 300) / 2);
        if (what > 100) return light_hsv(24 + what / 24, 175, 120 + what / 3);
        return light_hsv(165, 120, 12);
    }
    return light_sum(light_hsv(172, 235, 24 - k->row * 4), light_hsv(34, 90, light_near(k, 196, 2, 12)));
}
const light_mode light_city = {city, 0, 0};

/* The bars of a music player, with peaks that hang for a moment. cells: the bars, tints: the peaks. */
static void equaliser_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 25); ticks; ticks--) {
        uint8_t beat = (uint8_t)(s->t / 2);
        for (uint8_t c = 0; c < s->board->cols; c++) {
            uint8_t level = light_sharp(light_noise(c * 260 + 99, s->t));
            if (c < 5) level = most(level / 3, less(255 - beat, c * 30));
            s->cells[c] = most(less(s->cells[c], 14), level);
            s->tints[c] = most(less(s->tints[c], 3), s->cells[c]);
        }
    }
}
static light_rgb equaliser(light_state *s, spot k, uint8_t i) {
    uint8_t rows = s->board->rows, high = rows - 1 - k->row, c = (k->from + k->to) / 2;
    uint8_t hue = (uint8_t)(s->look.hue - high * 85 / (rows - 1));
    if (high && s->tints[c] * rows / 256 == high) return light_hsv(hue, s->look.sat / 2, 255);
    return light_hsv(hue, s->look.sat, most(clamp(s->cells[c] * rows - high * 256), 6));
}
const light_mode light_equaliser = {equaliser, equaliser_step, 0};

/* A dot draws the heartbeat across the keys, its line fades behind it. */
static int16_t beat_line(uint8_t p) {
    static const int8_t points[17] = {0, 0, 0, -13, 0, 0, 7, -62, 18, 0, 0, 0, -15, -15, 0, 0, 0};
    uint8_t             n          = (p & 127) / 8;
    return 48 + points[n] + (points[n + 1] - points[n]) * (p & 7) / 8;
}
static light_rgb cardio(light_state *s, spot k, uint8_t i) {
    int16_t top = 99, low = 0;
    int16_t age = (int16_t)(s->t / 8 % 288) - k->x;
    for (int8_t step = -6; step <= 6; step += 4) {
        int16_t y = beat_line((uint8_t)((k->x + step) * 8 / 7));
        if (y < top) top = y;
        if (y > low) low = y;
    }
    if (age < 0) age += 288;
    if (k->y < top - 7 || k->y > low + 7) return light_hsv(s->look.hue, s->look.sat, 5);
    return light_hsv(s->look.hue, age < 14 ? s->look.sat / 3 : s->look.sat, most(clamp(275 - age), 8));
}
const light_mode light_cardio = {cardio, 0, 0};

/* Red on the left and blue on the right flash in turns, twice each. */
static light_rgb patrol(light_state *s, spot k, uint8_t i) {
    uint8_t beat = (uint8_t)(s->t / 5);
    bool    left = k->x < 112;
    bool    mine = (beat < 128) == left;
    uint8_t v    = mine ? less(255, (uint8_t)((beat & 63) * 4)) : 0;
    return light_hsv(left ? 0 : 168, (beat & 63) < 6 && mine ? 150 : 255, most(v, 10));
}
const light_mode light_patrol = {patrol, 0, 0};

/* Coloured bulbs go through their programmes: in turns, running, breathing, twinkling. */
static light_rgb garland(light_state *s, spot k, uint8_t i) {
    static const uint8_t bulbs[5] = {0, 88, 28, 165, 215};
    uint8_t              kind     = (k->from + k->row * 2) % 5, v;
    switch (s->t / 7000 % 4) {
        case 0: v = ((kind + s->t / 700) & 1) ? 255 : 0; break;
        case 1: v = clamp(255 - (uint8_t)(s->t / 5 - k->x * 2 - k->row * 40) * 2); break;
        case 2: v = bump((uint8_t)(s->t / 9 + kind * 51)); break;
        default: v = light_sharp(light_noise(s->t / 2, i * 313)); break;
    }
    return light_hsv(bulbs[kind], 240, most(v, 14));
}
const light_mode light_garland = {garland, 0, 0};

/* A heart beats twice and rests. */
static light_rgb heart(light_state *s, spot k, uint8_t i) {
    static const int8_t wide[6] = {36, 46, 32, 9, -30, -30};
    uint8_t             p       = (uint8_t)(s->t / 4), part = k->y / 16;
    uint8_t             beat    = most(clamp(255 - p * 3), p > 60 ? clamp(200 - (p - 60) * 3) : 0);
    int16_t             side    = bare(k->x - 112);
    int16_t             edge    = wide[part] + (wide[part + 1] - wide[part]) * (k->y & 15) / 16 + beat / 24;
    if (side > edge || (k->y < 8 && side < 8)) return light_hsv(s->look.hue, s->look.sat, beat / 10);
    return light_hsv(s->look.hue, s->look.sat, (uint8_t)(130 + beat / 8 * 3 + (edge - side) / 2));
}
const light_mode light_heart = {heart, 0, 0};

/* Two eyes look about, blink and glance at the pressed keys.
 * n: where they look now, where they want to look, ticks until the next idea, the eyelids. */
static void gaze_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 25); ticks; ticks--) {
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
}
static void gaze_press(light_state *s, spot k, uint8_t i) {
    s->n[2] = (k->x - 112) / 6;
    s->n[3] = (k->y - 32) * 3 / 8;
    s->n[4] = 45;
}
static light_rgb gaze(light_state *s, spot k, uint8_t i) {
    int16_t dx  = k->x - (k->x < 112 ? 64 : 160), dy = k->y - 32;
    int16_t lid = s->n[5] ? bare(s->n[5] - 5) * 7 : 35;
    uint8_t r;
    if (light_far(dx, dy * 5 / 4) > 42 || bare(dy) > lid) return light_hsv(s->look.hue, s->look.sat, 6);
    r = light_far(dx - s->n[0] / 16, dy - s->n[1] / 16);
    if (r < 8) return (light_rgb){0, 0, 0};
    if (r < 21) return light_hsv(s->look.hue, s->look.sat, 255);
    return light_hsv(28, 25, 130);
}
const light_mode light_gaze = {gaze, gaze_step, gaze_press};

/* The user's text runs from right to left. n: the column at the left edge. */
static void ticker_step(light_state *s) {
    uint16_t all = light_text_width(s->facts) + s->board->cols;
    s->n[0]      = (s->n[0] + light_due(s, 150)) % all;
}
static light_rgb ticker(light_state *s, spot k, uint8_t i) {
    int16_t row    = k->row + 5 - s->board->rows;
    int16_t column = s->n[0] + (k->from + k->to) / 2 - s->board->cols;
    bool    on     = row >= 0 && column >= 0 && (light_text_column(s->facts, column) >> row & 1);
    return light_hsv(s->look.hue, s->look.sat, on ? 255 : 6);
}
const light_mode light_ticker = {ticker, ticker_step, 0};

/* The picture of a broken television: snow, torn lines, colours that come apart. */
static light_rgb glitch(light_state *s, spot k, uint8_t i) {
    uint8_t beat = (uint8_t)(s->t / 70);
    uint8_t roll = bump((uint8_t)(k->y * 2 - s->t / 12));
    uint8_t snow = scale(light_hash(i, beat), 40 + roll / 3);
    if (light_hash(k->row, beat / 3) > 226) return light_hsv((uint8_t)((k->from + beat) * 37), 255, 230);
    if (light_noise(s->t / 5, 40) > 165) return (light_rgb){snow, scale(light_hash(i, beat - 1), 60), scale(light_hash(i, beat + 1), 160)};
    return (light_rgb){snow, snow, snow};
}
const light_mode light_glitch = {glitch, 0, 0};

/* Rockets climb and burst. A dot is a rocket while it has a speed; vx keeps the height of the burst. */
static void fireworks_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < 4; n++) {
            light_dot *d = &s->dots[n];
            if (!d->life) {
                if (light_random(s) > 5) continue;
                d->x    = FINE(20 + light_pick(s, 185));
                d->y    = FINE(72);
                d->vx   = 6 + light_pick(s, 30);
                d->vy   = -34 - light_pick(s, 20);
                d->hue  = light_random(s);
                d->life = 255;
            } else if (d->vy) {
                d->y += d->vy;
                if (d->y < FINE(d->vx)) d->vy = 0;
            } else {
                d->life = less(d->life, 5);
            }
        }
    }
}
static light_rgb fireworks(light_state *s, spot k, uint8_t i) {
    light_rgb c = {0, 0, 3};
    for (uint8_t n = 0; n < 4; n++) {
        const light_dot *d = &s->dots[n];
        int16_t          x = WHOLE(d->x), y = WHOLE(d->y);
        uint8_t          far, size, v;
        if (!d->life) continue;
        if (d->vy) {
            c = light_sum(c, light_hsv(30, 110, most(light_near(k, x, y, 18), light_near(k, x, y + 13, 18) / 3)));
            continue;
        }
        far  = light_far(k->x - x, k->y - y);
        size = (uint8_t)(255 - d->life) / 4;
        v    = scale(clamp(270 - bare(far - size) * 12), light_hash(i, d->hue) > 90 ? 255 : 70);
        if (d->life > 230) v = most(v, clamp(255 - far * 7));
        c = light_sum(c, light_hsv((uint8_t)(d->hue + far / 3), size < 7 ? 60 : 235, scale(v, d->life)));
    }
    return c;
}
const light_mode light_fireworks = {fireworks, fireworks_step, 0};

/* A price wanders and draws its candles: green when it rose, red when it fell.
 * cells: the price at the borders of the columns, the last one still moves. n: steps since the last candle. */
static uint8_t market_walk(light_state *s, uint8_t price, uint8_t stride) {
    return clamp(price + light_pick(s, stride * 2 + 1) - stride + (128 - price) / 24);
}
static void market_step(light_state *s) {
    uint8_t cols = s->board->cols;
    if (s->fresh) {
        s->cells[0] = 100 + light_pick(s, 56);
        for (uint8_t c = 0; c < cols; c++) s->cells[c + 1] = market_walk(s, s->cells[c], 60);
    }
    for (uint8_t ticks = light_due(s, 90); ticks; ticks--) {
        s->cells[cols] = market_walk(s, s->cells[cols], 24);
        if (++s->n[0] < 10) continue;
        for (uint8_t c = 0; c < cols; c++) s->cells[c] = s->cells[c + 1];
        s->n[0] = 0;
    }
}
static light_rgb market(light_state *s, spot k, uint8_t i) {
    uint8_t c    = (k->from + k->to) / 2;
    uint8_t open = s->cells[c], shut = s->cells[c + 1];
    int16_t top  = 62 - most(open, shut) / 4, low = 62 - least(open, shut) / 4;
    int16_t away = k->y < top ? top - k->y : k->y > low ? k->y - low : 0;
    return light_hsv(shut >= open ? 90 : 0, 250, away < 9 ? 255 : away < 20 ? 34 : 4);
}
const light_mode light_market = {market, market_step, 0};
