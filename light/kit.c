/* SPDX-License-Identifier: MIT */
#include "kit.h"

static const uint8_t quarter[65] = {
    0,   3,   6,   9,   12,  16,  19,  22,  25,  28,  31,  34,  37,  40,  43,  46,  49,
    51,  54,  57,  60,  63,  65,  68,  71,  73,  76,  78,  81,  83,  85,  88,  90,  92,
    94,  96,  98,  100, 102, 104, 106, 107, 109, 111, 112, 113, 115, 116, 117, 118, 120,
    121, 122, 122, 123, 124, 125, 125, 126, 126, 126, 127, 127, 127, 127,
};

uint8_t light_wave(uint8_t t) {
    uint8_t part = t & 127;
    uint8_t up   = quarter[part > 64 ? 128 - part : part];
    return t < 128 ? 128 + up : 128 - up;
}

uint8_t light_shake(uint32_t *seed) {
    uint32_t n = *seed;
    n ^= n << 13;
    n ^= n >> 17;
    n ^= n << 5;
    *seed = n;
    return (uint8_t)(n >> 11);
}

uint8_t light_hash(uint8_t a, uint8_t b) {
    uint32_t n = (a * 0x9E3779B1u) ^ (b * 0x85EBCA77u);
    n ^= n >> 15;
    n *= 0x2C1B3C6Du;
    return (uint8_t)(n >> 24);
}

/* Slow at both ends, fast in the middle. */
static uint8_t ease(uint8_t t) { return (uint8_t)((((uint32_t)t * t) >> 8) * (768 - 2 * t) >> 8); }

static uint8_t between(uint8_t a, uint8_t b, uint8_t k) { return (uint8_t)(a + (b - a) * k / 256); }

uint8_t light_noise(uint32_t x, uint32_t y) {
    uint8_t left = (uint8_t)(x >> 8), top = (uint8_t)(y >> 8);
    uint8_t right = left + 1, low = top + 1;
    uint8_t kx = ease((uint8_t)x), ky = ease((uint8_t)y);
    uint8_t a = between(light_hash(left, top), light_hash(right, top), kx);
    uint8_t b = between(light_hash(left, low), light_hash(right, low), kx);
    return between(a, b, ky);
}

uint8_t light_sharp(uint8_t n) { return n <= 64 ? 0 : n >= 191 ? 255 : (uint8_t)((n - 64) * 2); }

light_rgb light_hsv(uint8_t h, uint8_t s, uint8_t v) {
    uint16_t place = (uint16_t)(h * 6);
    uint8_t  part  = (uint8_t)place;
    uint8_t  low   = scale(v, 255 - s);
    uint8_t  down  = scale(v, 255 - scale(s, part));
    uint8_t  up    = scale(v, 255 - scale(s, 255 - part));
    switch (place >> 8) {
        case 0: return (light_rgb){v, up, low};
        case 1: return (light_rgb){down, v, low};
        case 2: return (light_rgb){low, v, up};
        case 3: return (light_rgb){low, down, v};
        case 4: return (light_rgb){up, low, v};
        default: return (light_rgb){v, low, down};
    }
}

light_rgb light_glow(uint8_t heat, uint8_t hue) {
    if (heat < 96) return light_hsv(hue, 255, (uint8_t)(heat * 5 / 2));
    if (heat < 192) return light_hsv((uint8_t)(hue + (heat - 96) / 3), 255, 255);
    return light_hsv(hue + 32, (uint8_t)(255 - (heat - 192) * 3), 255);
}

light_rgb light_mix(light_rgb a, light_rgb b, uint8_t k) {
    return (light_rgb){between(a.r, b.r, k), between(a.g, b.g, k), between(a.b, b.b, k)};
}

light_rgb light_sum(light_rgb a, light_rgb b) { return (light_rgb){plus(a.r, b.r), plus(a.g, b.g), plus(a.b, b.b)}; }

light_rgb light_dim(light_rgb c, uint8_t by) { return (light_rgb){scale(c.r, by), scale(c.g, by), scale(c.b, by)}; }

uint8_t light_far(int16_t dx, int16_t dy) {
    uint16_t a = bare(dx), b = bare(dy);
    uint16_t d = a > b ? a + b * 3 / 8 : b + a * 3 / 8;
    return d > 255 ? 255 : (uint8_t)d;
}

uint8_t light_turn(int16_t dx, int16_t dy) {
    uint16_t ax = bare(dx), ay = bare(dy);
    uint8_t  a;
    if (ax == 0 && ay == 0) return 0;
    a = (uint8_t)(ax > ay ? ay * 32 / ax : 64 - ax * 32 / ay);
    if (dx < 0) a = 128 - a;
    return dy < 0 ? (uint8_t)(0 - a) : a;
}

static uint8_t away(spot k, int16_t x, int16_t y) {
    int16_t dx = bare(k->x - x) - k->half;
    return light_far(dx > 0 ? dx : 0, k->y - y);
}

uint8_t light_near(spot k, int16_t x, int16_t y, uint8_t slope) {
    uint16_t lost = (uint16_t)(away(k, x, y) * slope);
    return lost < 255 ? (uint8_t)(255 - lost) : 0;
}

uint8_t light_ticks(uint32_t t, uint32_t *next, uint16_t every) {
    uint8_t ticks = 0;
    while ((int32_t)(t - *next) >= 0 && ticks < 8) {
        *next += every;
        ticks++;
    }
    if (ticks == 8) *next = t + every;
    return ticks;
}

uint8_t light_nearest(const light_state *s, int16_t x, int16_t y) {
    uint8_t best = 0, closest = 255;
    for (uint8_t i = 0; i < s->board->keys; i++) {
        uint8_t d = away(&s->board->spots[i], x, y);
        if (d < closest) {
            closest = d;
            best    = i;
        }
    }
    return best;
}

uint8_t light_cell(const uint8_t *cells, spot k) {
    uint8_t v = 0;
    for (uint8_t c = k->from; c <= k->to; c++) v = most(v, cells[CELL(k->row, c)]);
    return v;
}
