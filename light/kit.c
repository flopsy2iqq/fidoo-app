/* SPDX-License-Identifier: MIT */
#include "kit.h"

static const uint8_t quarter[65] = {
    0,   3,   6,   9,   12,  16,  19,  22,  25,  28,  31,  34,  37,  40,  43,  46,  49,
    51,  54,  57,  60,  63,  65,  68,  71,  73,  76,  78,  81,  83,  85,  88,  90,  92,
    94,  96,  98,  100, 102, 104, 106, 107, 109, 111, 112, 113, 115, 116, 117, 118, 120,
    121, 122, 122, 123, 124, 125, 125, 126, 126, 126, 127, 127, 127, 127,
};

uint8_t light_plus(int a, int b) { return light_clamp(a + b); }

uint8_t light_clamp(int v) { return v < 0 ? 0 : v > 255 ? 255 : v; }

int light_limit(int v, int top) { return v > top ? top : v < -top ? -top : v; }

uint8_t light_wave(int t) {
    int part = t & 127, up = quarter[part > 64 ? 128 - part : part];
    return t & 128 ? 128 - up : 128 + up;
}

int light_swing(int t, int reach) { return (light_wave(t) - 128) * reach >> 7; }

uint8_t light_shake(uint32_t *seed) {
    uint32_t n = *seed;
    n ^= n << 13;
    n ^= n >> 17;
    n ^= n << 5;
    *seed = n;
    return (uint8_t)(n >> 11);
}

uint8_t light_random(light_state *s) { return light_shake(&s->seed); }

uint8_t light_pick(light_state *s, int below) { return light_random(s) * below >> 8; }

uint8_t light_hash(int a, int b) {
    uint32_t n = ((a & 255) * 0x9E3779B1u) ^ ((b & 255) * 0x85EBCA77u);
    n ^= n >> 15;
    n *= 0x2C1B3C6Du;
    return (uint8_t)(n >> 24);
}

/* Slow at both ends, fast in the middle. */
static int ease(int t) { return (t * t >> 8) * (768 - 2 * t) >> 8; }

static int between(int a, int b, int k) { return a + ((b - a) * k >> 8); }

uint8_t light_noise(uint32_t x, uint32_t y) {
    int left = (int)(x >> 8), kx = ease(x & 255), row[2];
    for (int n = 0; n < 2; n++) {
        int top = (int)(y >> 8) + n;
        row[n]  = between(light_hash(left, top), light_hash(left + 1, top), kx);
    }
    return between(row[0], row[1], ease(y & 255));
}

uint8_t light_sharp(int n) { return light_clamp((n - 64) * 2); }

ink light_hsv(int h, int s, int v) {
    /* Where the greatest part of the colour and the middle one go, for every sixth of the circle. */
    static const uint8_t great[6] = {0, 8, 8, 16, 16, 0}, middling[6] = {8, 0, 16, 8, 0, 16};
    int place = (h & 255) * 6, sixth = place >> 8, part = place & 255, low, mid;
    s &= 255;
    v &= 255;
    low = scale(v, 255 - s);
    mid = scale(v, 255 - scale(s, sixth & 1 ? part : 255 - part));
    return low * 0x010101u + ((ink)(v - low) << great[sixth]) + ((ink)(mid - low) << middling[sixth]);
}

ink light_chosen(const light_state *s, int turn, int v) { return light_hsv(s->look.hue + turn, s->look.sat, v); }

ink light_glow(int heat, int hue) {
    if (heat < 96) return light_hsv(hue, 255, heat * 5 / 2);
    if (heat < 192) return light_hsv(hue + (heat - 96) / 3, 255, 255);
    return light_hsv(hue + 32, 255 - (heat - 192) * 3, 255);
}

/* Red and blue lie far enough apart to be counted together. */
#define RED_BLUE 0xFF00FFu
#define GREEN 0x00FF00u

ink light_mix(ink a, ink b, int k) {
    ink rest = 256 - k;
    return (((a & RED_BLUE) * rest + (b & RED_BLUE) * k) >> 8 & RED_BLUE) | (((a & GREEN) * rest + (b & GREEN) * k) >> 8 & GREEN);
}

ink light_sum(ink a, ink b) {
    const ink top  = 0x808080;
    ink       low  = (a & ~top) + (b & ~top);
    ink       over = ((a & b) | ((a | b) & low)) & top;
    return (low ^ ((a ^ b) & top)) | ((over << 1) - (over >> 7));
}

ink light_add(ink c, int h, int s, int v) { return light_sum(c, light_hsv(h, s, v)); }

ink light_dim(ink c, int by) {
    by++;
    return ((c & RED_BLUE) * by >> 8 & RED_BLUE) | ((c & GREEN) * by >> 8 & GREEN);
}

ink light_take(const light_rgb *c) { return INK(c->r, c->g, c->b); }

void light_give(light_rgb *out, ink c) {
    out->r = (uint8_t)c;
    out->g = (uint8_t)(c >> 8);
    out->b = (uint8_t)(c >> 16);
}

uint8_t light_far(int dx, int dy) {
    int a = bare(dx), b = bare(dy);
    return light_clamp(a > b ? a + b * 3 / 8 : b + a * 3 / 8);
}

uint8_t light_turn(int dx, int dy) {
    int ax = bare(dx), ay = bare(dy), a;
    if (ax + ay == 0) return 0;
    a = ax > ay ? ay * 32 / ax : 64 - ax * 32 / ay;
    if (dx < 0) a = 128 - a;
    return (uint8_t)(dy < 0 ? -a : a);
}

static int away(spot k, int x, int y) { return light_far(most(bare(k->x - x) - k->half, 0), k->y - y); }

uint8_t light_near(spot k, int x, int y, int slope) { return light_clamp(255 - away(k, x, y) * slope); }

uint8_t light_near_dot(spot k, const light_dot *d, int slope) { return light_near(k, WHOLE(d->x), WHOLE(d->y), slope); }

int light_nearest(const light_state *s, int x, int y) {
    int best = 0, closest = 256;
    for (int i = 0; i < s->board->keys; i++) {
        int d = away(&s->board->spots[i], x, y);
        if (d < closest) {
            closest = d;
            best    = i;
        }
    }
    return best;
}

void light_fly(light_dot *d) {
    d->x += d->vx;
    d->y += d->vy;
}

void light_fade(uint8_t *cells, int by) {
    for (int i = 0; i < LIGHT_CELLS; i++) cells[i] = less(cells[i], by);
}

int light_ticks(uint32_t t, uint32_t *next, int every) {
    int ticks = 0;
    while ((int32_t)(t - *next) >= 0) {
        if (++ticks > 8) {
            *next = t + every;
            return 8;
        }
        *next += every;
    }
    return ticks;
}

int light_cell(const uint8_t *cells, spot k) {
    int v = 0;
    for (int c = k->from; c <= k->to; c++) v = most(v, cells[CELL(k->row, c)]);
    return v;
}
