/* Small integer tools shared by the light modes.
 *
 * SPDX-License-Identifier: MIT
 */
#pragma once

#include "light.h"

typedef const light_spot *spot;

/* One mode of the keys. All parts but shade may be missing. */
typedef struct {
    light_rgb (*shade)(light_state *s, spot k, uint8_t i); /* the colour of key i */
    void (*step)(light_state *s);                          /* once for every picture */
    void (*press)(light_state *s, spot k, uint8_t i);      /* key i went down */
} light_mode;

#define LIGHT_DECLARE(name) extern const light_mode light_##name;
LIGHT_MODES(LIGHT_DECLARE)

/* Positions of dots are kept in 1/32 of a step. */
#define FINE(v) ((int16_t)((v) * 32))
#define WHOLE(v) ((int16_t)((v) / 32))

static inline uint8_t least(uint8_t a, uint8_t b) { return a < b ? a : b; }
static inline uint8_t most(uint8_t a, uint8_t b) { return a > b ? a : b; }
static inline uint8_t less(uint8_t a, uint8_t b) { return a > b ? a - b : 0; }
static inline uint8_t plus(uint8_t a, uint8_t b) { return a > 255 - b ? 255 : a + b; }
static inline uint8_t scale(uint8_t a, uint8_t by) { return (uint16_t)(a * (by + 1)) >> 8; }
static inline uint8_t clamp(int32_t v) { return v < 0 ? 0 : v > 255 ? 255 : (uint8_t)v; }
static inline int16_t bare(int16_t v) { return v < 0 ? -v : v; }
static inline int16_t limit(int16_t v, int16_t top) { return v > top ? top : v < -top ? -top : v; }

/* A sine as a byte: 128 at 0, 255 at 64, 128 at 128 and 1 at 192. */
uint8_t light_wave(uint8_t t);
/* A cosine-like bump: 0 at 0, 255 at 128, 0 at 255. */
static inline uint8_t bump(uint8_t t) { return light_wave(t - 64); }

/* A random byte, and one below `below`. */
uint8_t light_shake(uint32_t *seed);
static inline uint8_t light_random(light_state *s) { return light_shake(&s->seed); }
static inline uint8_t light_pick(light_state *s, uint8_t below) { return (uint16_t)(light_random(s) * below) >> 8; }
/* The same pair of numbers always gives the same byte. */
uint8_t light_hash(uint8_t a, uint8_t b);
/* A smooth random surface. 256 steps lead from one bump to the next. */
uint8_t light_noise(uint32_t x, uint32_t y);
/* Pulls the middle of a noise value apart, so that it reaches both ends. */
uint8_t light_sharp(uint8_t n);

light_rgb light_hsv(uint8_t h, uint8_t s, uint8_t v);
/* The glow of something hot: black, the hue, a lighter neighbour, almost white. */
light_rgb light_glow(uint8_t heat, uint8_t hue);
/* a at 0, b at 255 */
light_rgb light_mix(light_rgb a, light_rgb b, uint8_t k);
light_rgb light_sum(light_rgb a, light_rgb b);
light_rgb light_dim(light_rgb c, uint8_t by);

/* The distance, a few percent off, 255 at most. */
uint8_t light_far(int16_t dx, int16_t dy);
/* The direction: 0 to the right, 64 down, 128 to the left, 192 up. */
uint8_t light_turn(int16_t dx, int16_t dy);
/* How strongly a dot at (x, y) lights the key: 255 at the dot, less by `slope` for every step away. */
uint8_t light_near(spot k, int16_t x, int16_t y, uint8_t slope);
static inline uint8_t light_near_dot(spot k, const light_dot *d, uint8_t slope) {
    return light_near(k, WHOLE(d->x), WHOLE(d->y), slope);
}

/* How many ticks of `every` milliseconds have come since the last call, 8 at most. */
uint8_t light_ticks(uint32_t t, uint32_t *next, uint16_t every);
static inline uint8_t light_due(light_state *s, uint16_t every) { return light_ticks(s->t, &s->next, every); }
/* The key nearest to a point. */
uint8_t light_nearest(const light_state *s, int16_t x, int16_t y);

/* A few modes play on a grid. It has 16 columns in memory, whatever the keyboard has. */
#define CELL(row, col) ((uint8_t)((row) * 16 + (col)))
/* The greatest of the cells that lie under a key. */
uint8_t light_cell(const uint8_t *cells, spot k);

/* One column of the running text: five bits, the lowest is the top row. */
uint8_t light_text_column(const light_facts *f, uint16_t column);
/* The width of the whole text in columns. */
uint16_t light_text_width(const light_facts *f);
/* A glyph in Morse code: after the leading 1 every bit is a dot (0) or a dash (1). 0 is a pause. */
uint8_t light_text_morse(uint8_t glyph);
