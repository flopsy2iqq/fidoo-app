/* Small integer tools shared by the light modes.
 *
 * The processor of a keyboard counts in 32 bits, and every smaller type costs it an instruction more. So these
 * functions take plain numbers and cut them down themselves, and a colour travels as one number.
 *
 * SPDX-License-Identifier: MIT
 */
#pragma once

#include "light.h"

typedef const light_spot *spot;

/* Red is the lowest byte, then come green and blue. */
typedef uint32_t ink;
#define INK(r, g, b) ((ink)(r) | (ink)(g) << 8 | (ink)(b) << 16)

/* One mode of the keys. All parts but shade may be missing. */
typedef struct {
    ink (*shade)(light_state *s, spot k, int i);  /* the colour of key i */
    void (*step)(light_state *s);                 /* moves the picture on */
    void (*press)(light_state *s, spot k, int i); /* key i went down */
    uint16_t every;                               /* milliseconds between two steps, 0 for a step in every picture */
} light_mode;

#define LIGHT_DECLARE(name) extern const light_mode light_##name;
LIGHT_MODES(LIGHT_DECLARE)

/* Positions of dots are kept in 1/32 of a step. */
#define FINE(v) ((v) * 32)
#define WHOLE(v) ((v) >> 5)

static inline int least(int a, int b) { return a < b ? a : b; }
static inline int most(int a, int b) { return a > b ? a : b; }
static inline int less(int a, int b) { return a > b ? a - b : 0; }
static inline int scale(int a, int by) { return a * (by + 1) >> 8; }
static inline int bare(int v) { return v < 0 ? -v : v; }
/* a + b, but 255 at most */
uint8_t light_plus(int a, int b);
/* v, but not below 0 and not above 255 */
uint8_t light_clamp(int v);
/* v, but no further from 0 than top */
int light_limit(int v, int top);

/* A sine as a byte: 128 at 0, 255 at 64, 128 at 128 and 1 at 192. */
uint8_t light_wave(int t);
/* A cosine-like bump: 0 at 0, 255 at 128, 0 at 255. */
static inline uint8_t bump(int t) { return light_wave(t - 64); }
/* The same sine from -reach to reach. */
int light_swing(int t, int reach);

/* A random byte, and one below `below`. */
uint8_t light_shake(uint32_t *seed);
uint8_t light_random(light_state *s);
uint8_t light_pick(light_state *s, int below);
/* The same pair of bytes always gives the same byte. */
uint8_t light_hash(int a, int b);
/* A smooth random surface. 256 steps lead from one bump to the next. */
uint8_t light_noise(uint32_t x, uint32_t y);
/* Pulls the middle of a noise value apart, so that it reaches both ends. */
uint8_t light_sharp(int n);

ink light_hsv(int h, int s, int v);
/* The colour that the user chose, with the hue turned a little. */
ink light_chosen(const light_state *s, int turn, int v);
/* The glow of something hot: black, the hue, a lighter neighbour, almost white. */
ink light_glow(int heat, int hue);
/* a at 0, b at 255 */
ink light_mix(ink a, ink b, int k);
ink light_sum(ink a, ink b);
/* c and a colour given by hue, saturation and value */
ink light_add(ink c, int h, int s, int v);
ink light_dim(ink c, int by);
/* From and to the form in which the world outside sees colours. */
ink light_take(const light_rgb *c);
void light_give(light_rgb *out, ink c);

/* The distance, a few percent off, 255 at most. */
uint8_t light_far(int dx, int dy);
/* The direction: 0 to the right, 64 down, 128 to the left, 192 up. */
uint8_t light_turn(int dx, int dy);
/* How strongly a dot at (x, y) lights the key: 255 at the dot, less by `slope` for every step away. */
uint8_t light_near(spot k, int x, int y, int slope);
uint8_t light_near_dot(spot k, const light_dot *d, int slope);
/* The key nearest to a point. */
int light_nearest(const light_state *s, int x, int y);
/* The column in the middle of a key. */
static inline int middle(spot k) { return (k->from + k->to) / 2; }

/* Moves a dot by its speed. */
void light_fly(light_dot *d);
/* Takes `by` away from all the cells. */
void light_fade(uint8_t *cells, int by);
/* How many ticks of `every` milliseconds have come since the last call, 8 at most. */
int light_ticks(uint32_t t, uint32_t *next, int every);

/* A few modes play on a grid. It has 16 columns in memory, whatever the keyboard has. */
#define CELL(row, col) ((row) * 16 + (col))
/* The greatest of the cells that lie under a key. */
int light_cell(const uint8_t *cells, spot k);

/* One column of the running text: five bits, the lowest is the top row. */
int light_text_column(const light_facts *f, int column);
/* The width of the whole text in columns. */
int light_text_width(const light_facts *f);
/* A glyph in Morse code: after the leading 1 every bit is a dot (0) or a dash (1). 0 is a pause. */
int light_text_morse(int glyph);
