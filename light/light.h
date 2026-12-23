/* Fidoo light engine: light modes for small keyboards.
 *
 * The same code runs in two places: in the keyboard's firmware and in Fidoo App, which draws its
 * previews with it. So it knows nothing about either. It gets the places of the keys, the settings and
 * the time that has passed, and answers with colours. Integers only, no allocation, no C library.
 *
 * SPDX-License-Identifier: MIT
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#define LIGHT_KEYS 84  /* the QK75 has 82 */
#define LIGHT_CELLS 96 /* a grid of 6 rows and 16 columns */
#define LIGHT_DOTS 14
#define LIGHT_LAMPS 3
#define LIGHT_TEXT 32
#define LIGHT_NO_KEY 255
#define LIGHT_GLYPHS 85 /* how many characters text.c can draw */

typedef struct {
    uint8_t r, g, b;
} light_rgb;

/* Where a key is. The whole keyboard is 224 wide and 64 high, as in QMK. */
typedef struct {
    uint8_t x, y;     /* the centre */
    uint8_t half;     /* how much further than a square key it reaches to each side */
    uint8_t row;      /* 0 is the top row */
    uint8_t from, to; /* the columns of the grid that it covers */
} light_spot;

typedef struct {
    const light_spot *spots;
    uint8_t keys, cols, rows;
} light_board;

typedef struct {
    uint8_t hue, sat, val, speed;
} light_look;

/* What the modes may show about the keyboard. */
typedef struct {
    uint8_t battery;          /* 0..100 */
    uint8_t charging;         /* 0 or 1, like the next two */
    uint8_t caps;             /* Caps Lock */
    uint8_t lock;             /* the Win key is locked */
    uint8_t link;             /* 0 cable, 1 dongle, 2..4 Bluetooth */
    uint8_t length;           /* of the text, LIGHT_TEXT at most */
    uint8_t text[LIGHT_TEXT]; /* numbers of glyphs below LIGHT_GLYPHS, see text.c */
} light_facts;

/* A picture painted by the user. It lies over a mode, which shows through where nothing is painted. */
typedef struct {
    uint8_t   motion;                        /* one of LIGHT_MOTIONS */
    uint8_t   under;                         /* the mode below, or LIGHT_NONE */
    uint8_t   painted[(LIGHT_KEYS + 7) / 8]; /* a bit for every key, the lowest first */
    light_rgb keys[LIGHT_KEYS];
} light_picture;

typedef struct {
    int32_t x, y, vx, vy; /* 1/32 of a step of the coordinates */
    uint8_t hue, life;
} light_dot;

/* The memory of a running mode. Only light_start may prepare it. */
typedef struct {
    const light_board *board;
    const light_facts *facts;
    light_look look;
    uint8_t mode;
    uint8_t fresh;    /* nothing has been drawn yet */
    uint32_t now;     /* milliseconds since the mode was chosen */
    uint32_t t;       /* the same, stretched by the speed setting */
    uint32_t rest;    /* what did not fit into a whole millisecond of t */
    uint32_t next;    /* when the next tick is due, see light_due */
    uint32_t seed;
    uint32_t pressed; /* `now` of the last key press */
    uint8_t key;      /* the last pressed key or LIGHT_NO_KEY */
    uint8_t busy;     /* how fast the user types, falls by itself */
    int32_t n[8];     /* every mode decides for itself what these four hold */
    uint8_t cells[LIGHT_CELLS], tints[LIGHT_CELLS];
    light_dot dots[LIGHT_DOTS];
    uint8_t touch[LIGHT_CELLS]; /* 255 when a key goes down, then it falls to 0 within a second */
} light_state;

/* The same for the indicator. */
typedef struct {
    uint8_t mode, fresh, busy, speed;
    uint32_t now, t, rest, next, seed, pressed;
    int32_t n[4];
    uint8_t level[LIGHT_LAMPS], tint[LIGHT_LAMPS];
} light_lamp_state;

/* Modes of the keys. The place in the list is the mode's number. Keyboards and settings files remember
 * these numbers, so new modes go to the end. */
#define LIGHT_MODES(M)                                                                                     \
    M(flame) M(aurora) M(surf) M(lava) M(snow) M(storm) M(fireflies) M(day) M(aquarium) M(volcano)         \
    M(meteors) M(hole) M(orbits) M(warp) M(eclipse) M(nova)                                                \
    M(plasma) M(stripes) M(chess) M(wipe) M(lasers) M(radar) M(vessel) M(helix) M(minute)                  \
    M(city) M(equaliser) M(cardio) M(patrol) M(garland) M(heart) M(gaze) M(ticker) M(glitch) M(fireworks)  \
    M(market)                                                                                              \
    M(life) M(snake) M(pong) M(blocks) M(chase) M(highway) M(balls)                                        \
    M(trail) M(wildfire) M(frost) M(palette) M(swarm) M(piano) M(shards) M(speedo) M(echo) M(spotlight)    \
    M(duel) M(trainer) M(domino)

/* Modes of the indicator, under the same rule. */
#define LIGHT_LAMP_MODES(M)                                                                                \
    M(charge) M(carousel) M(pulse) M(candle) M(police) M(comet) M(filling) M(sparks) M(tempo) M(status)    \
    M(answer) M(mirror) M(morse) M(traffic) M(metronome) M(sunset) M(aircraft) M(slots) M(counter)         \
    M(neon) M(welding) M(own)

/* How a painted picture moves. */
#define LIGHT_MOTIONS(M) M(still) M(breath) M(twinkle) M(wave) M(drift) M(shift) M(press) M(reveal)

#define LIGHT_NUMBER(name) LIGHT_##name,
#define LIGHT_LAMP_NUMBER(name) LIGHT_LAMP_##name,
#define LIGHT_MOTION_NUMBER(name) LIGHT_MOTION_##name,
enum { LIGHT_MODES(LIGHT_NUMBER) LIGHT_MODE_COUNT, LIGHT_NONE = 255 };
enum { LIGHT_LAMP_MODES(LIGHT_LAMP_NUMBER) LIGHT_LAMP_COUNT };
enum { LIGHT_MOTIONS(LIGHT_MOTION_NUMBER) LIGHT_MOTION_COUNT };

/* Chooses a mode, or LIGHT_NONE for the dark. The seed makes one run differ from another. */
void light_start(light_state *s, uint8_t mode, uint32_t seed);

/* Moves the picture on by `passed` milliseconds. The pointers must live until the colours are read. */
void light_step(light_state *s, const light_board *board, const light_facts *facts, light_look look, uint16_t passed);

/* The colour of one key after light_step. `picture` may be missing. */
void light_key(light_state *s, const light_picture *picture, uint8_t key, light_rgb *out);

/* A key went down. */
void light_press(light_state *s, const light_board *board, uint8_t key);

/* The key that somebody at the keyboard might press next: the previews need a typist. */
uint8_t light_typist(light_state *s, const light_board *board);

void light_lamp_start(light_lamp_state *s, uint8_t mode, uint32_t seed);

/* The colours of the indicator. `near` is the colour of the keys next to it, `own` holds three colours
 * chosen by the user; both may be missing. */
void light_lamp_step(light_lamp_state *s, const light_facts *facts, light_look look, uint16_t passed, const light_rgb *near,
                     const light_rgb *own, light_rgb out[LIGHT_LAMPS]);
void light_lamp_press(light_lamp_state *s);

/* For callers that cannot see the structures. */
uint16_t light_state_size(void);
uint16_t light_lamp_state_size(void);
