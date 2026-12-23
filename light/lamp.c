/* Modes of the indicator: three lights one above the other, the first is the top one.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

typedef struct {
    const light_facts *facts;
    const light_rgb   *near, *own;
    light_look         look;
} view;

typedef void lamp(light_lamp_state *s, const view *v, light_rgb *out);

static uint8_t due(light_lamp_state *s, uint16_t every) { return light_ticks(s->t, &s->next, every); }
static uint8_t dice(light_lamp_state *s) { return light_shake(&s->seed); }
static light_rgb look(const view *v, uint8_t val) { return light_hsv(v->look.hue, v->look.sat, val); }

/* The battery: the lights go out from the top, the colour goes from green to red. Charging runs upwards. */
static void charge(light_lamp_state *s, const view *v, light_rgb *out) {
    uint8_t full = v->facts->battery, hue = full * 85 / 100;
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        uint8_t place = LIGHT_LAMPS - 1 - n, val = clamp((full * 3 - place * 100) * 255 / 100);
        if (v->facts->charging) val = most(val / 3, clamp(255 - (uint8_t)(s->t / 4 - place * 60) * 2));
        else if (full < 15) val = scale(val < 90 && !place ? 90 : val, bump((uint8_t)(s->t / 5)));
        out[n] = light_hsv(hue, 255, val);
    }
}

/* Three colours change places. */
static void carousel(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = light_hsv((uint8_t)(v->look.hue + (n + s->t / 450) % 3 * 85), 250, 255);
}

/* A heartbeat spreads from the middle. */
static void pulse(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        uint8_t p    = (uint8_t)(s->t / 4 - (n == 1 ? 0 : 14));
        uint8_t beat = most(clamp(255 - p * 4), p > 60 ? clamp(190 - (p - 60) * 4) : 0);
        out[n]       = look(v, most(n == 1 ? beat : beat * 2 / 3, 8));
    }
}

/* The flame of a candle: steady at the wick, restless at the tip. */
static void candle(light_lamp_state *s, const view *v, light_rgb *out) {
    uint8_t draught = light_noise(s->t, 7), puff = light_noise(s->t * 3, 90);
    out[0]          = light_hsv(16, 235, scale(light_sharp(draught), 60 + puff / 2));
    out[1]          = light_hsv(20, 225, 130 + draught / 4 + puff / 5);
    out[2]          = light_hsv(24, 200, 200 + puff / 5);
}

static void police(light_lamp_state *s, const view *v, light_rgb *out) {
    uint8_t beat = (uint8_t)(s->t / 5), flash = less(255, (uint8_t)((beat & 63) * 4));
    out[0]       = light_hsv(0, 255, beat < 128 ? flash : 0);
    out[1]       = light_hsv(beat < 128 ? 0 : 168, 255, flash / 5);
    out[2]       = light_hsv(168, 255, beat < 128 ? 0 : flash);
}

/* A light runs up and down with a tail. */
static void comet(light_lamp_state *s, const view *v, light_rgb *out) {
    uint8_t place = (uint8_t)(s->t / 5) >> 6;
    for (uint8_t ticks = due(s, 16); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_LAMPS; n++) s->level[n] = less(s->level[n], 7);
    }
    s->level[place == 3 ? 1 : place] = 255;
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = look(v, scale(s->level[n], s->level[n]));
}

/* Colour rises from the bottom and sinks again, then comes the next one. */
static void filling(light_lamp_state *s, const view *v, light_rgb *out) {
    uint16_t p     = s->t / 4 % 1024;
    int16_t  level = p < 512 ? p * 2 : 2046 - p * 2;
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        out[n] = light_hsv((uint8_t)(v->look.hue + s->t / 4096 * 40), v->look.sat, clamp(level - (LIGHT_LAMPS - 1 - n) * 256));
    }
}

/* Short sparks jump out of the dark. */
static void sparks(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t ticks = due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_LAMPS; n++) s->level[n] = dice(s) < 9 ? 255 : less(s->level[n], 17);
    }
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = light_glow(scale(s->level[n], 235), v->look.hue);
}

/* How fast one types: green, yellow, red. */
static void tempo(light_lamp_state *s, const view *v, light_rgb *out) {
    static const uint8_t hues[LIGHT_LAMPS] = {0, 38, 88};
    for (uint8_t ticks = due(s, 20); ticks; ticks--) s->n[0] += limit(s->busy * 4 - s->n[0], 16);
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = light_hsv(hues[n], 250, most(clamp(s->n[0] - (LIGHT_LAMPS - 1 - n) * 256), 10));
}

/* Top: Caps Lock. Middle: the locked Win key. Bottom: the connection, blinking when the battery is low. */
static void status(light_lamp_state *s, const view *v, light_rgb *out) {
    static const uint8_t links[5] = {0, 88, 165, 140, 195};
    uint8_t              link     = v->facts->link < 5 ? v->facts->link : 0;
    bool                 low      = v->facts->battery < 15 && !v->facts->charging;
    out[0]                        = light_hsv(0, 0, v->facts->caps ? 255 : 6);
    out[1]                        = light_hsv(0, 255, v->facts->lock ? 255 : 8);
    out[2]                        = low ? light_hsv(0, 255, s->t / 500 & 1 ? 255 : 0) : light_hsv(links[link], link ? 250 : 0, 150);
}

/* Every key press flashes in the next colour. */
static void answer(light_lamp_state *s, const view *v, light_rgb *out) {
    uint32_t past = s->now - s->pressed;
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        uint8_t fade = s->n[0] ? clamp(290 - (int32_t)(past > 9999 ? 9999 : past) / 2 - (n == 1 ? 0 : 60)) : 0;
        out[n]       = light_hsv((uint8_t)(v->look.hue + s->n[0] * 23), v->look.sat, most(fade, 8));
    }
}

/* The keys next to it go on in the indicator. */
static void mirror(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = v->near ? v->near[n] : look(v, 120);
}

/* The user's text in Morse code: the middle light for a dot, all three for a dash.
 * n: the letter, the sign in it, whether it is lit, how long it stays so. */
static void morse(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t ticks = due(s, 170); ticks; ticks--) {
        uint8_t code, signs = 0;
        if (s->n[3] > 1) {
            s->n[3]--;
            continue;
        }
        if (s->n[0] >= v->facts->length) s->n[0] = 0;
        code = v->facts->length ? light_text_morse(v->facts->text[s->n[0]]) : 0;
        while (code >> (signs + 1)) signs++;
        if (s->n[2]) {
            s->n[2] = 0;
            s->n[3] = 1;
            if (++s->n[1] < signs) continue;
            s->n[1] = 0;
            s->n[3] = ++s->n[0] < v->facts->length ? 3 : 9;
        } else if (!signs) {
            s->n[0]++;
            s->n[3] = 4;
        } else {
            s->n[2] = code >> (signs - 1 - s->n[1]) & 1 ? 2 : 1;
            s->n[3] = s->n[2] * 2 - 1;
        }
    }
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = look(v, s->n[2] == 2 || (s->n[2] && n == 1) ? 255 : 5);
}

static void traffic(light_lamp_state *s, const view *v, light_rgb *out) {
    uint32_t p = s->t % 9500;
    out[0]     = light_hsv(0, 255, p < 4000 ? 255 : 7);
    out[1]     = light_hsv(34, 255, (p >= 3000 && p < 4000) || p >= 8500 ? 255 : 7);
    out[2]     = light_hsv(92, 255, p >= 4000 && (p < 7000 || (p < 8500 && p / 250 & 1)) ? 255 : 7);
}

/* The pendulum of a metronome, 120 beats a minute at the usual speed. Every fourth beat is stronger. */
static void metronome(light_lamp_state *s, const view *v, light_rgb *out) {
    uint32_t beat = s->t / 500;
    uint8_t  fade = clamp(255 - (int32_t)(s->t % 500) * 3 / 4);
    out[0]        = look(v, beat & 1 ? 8 : fade);
    out[1]        = beat & 3 ? look(v, most(clamp(90 - bare(s->t % 500 - 250)), 5)) : light_hsv(40, 30, fade);
    out[2]        = look(v, beat & 1 ? fade : 8);
}

/* The sky after sunset, slowly flowing from orange to violet. */
static void sunset(light_lamp_state *s, const view *v, light_rgb *out) {
    static const uint8_t hues[LIGHT_LAMPS] = {196, 232, 14};
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        out[n] = light_hsv((uint8_t)(hues[n] + light_noise(s->t / 9, n * 90) / 6 - 21), 225, 150 + light_noise(s->t / 7 + 5000, n * 120) * 2 / 5);
    }
}

/* The lights of an aircraft: steady red and green at the wings, a double white flash between them. */
static void aircraft(light_lamp_state *s, const view *v, light_rgb *out) {
    uint32_t p = s->t % 1400;
    out[0]     = light_hsv(0, 255, 150);
    out[1]     = light_hsv(0, 0, p < 60 || (p > 170 && p < 230) ? 255 : 0);
    out[2]     = light_hsv(88, 255, 150);
}

/* A slot machine: the reels stop one after another, three of a kind win.
 * n: ticks since the lever was pulled. tint: the colours. */
static void slots(light_lamp_state *s, const view *v, light_rgb *out) {
    bool won;
    for (uint8_t ticks = due(s, 70); ticks; ticks--) {
        if (++s->n[0] > 85) s->n[0] = 0;
        for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
            if (s->n[0] < 18 + n * 14) s->tint[n] = (dice(s) >> 6) * 64;
        }
    }
    won = s->n[0] > 46 && s->tint[0] == s->tint[1] && s->tint[1] == s->tint[2];
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        bool stopped = s->n[0] >= 18 + n * 14;
        out[n]       = light_hsv(s->tint[n], 250, won && (s->n[0] & 2) ? 20 : stopped ? 255 : 110);
    }
}

/* Counts seconds in binary, the lowest digit at the bottom. */
static void counter(light_lamp_state *s, const view *v, light_rgb *out) {
    uint8_t number = (uint8_t)(s->t / 1000);
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = look(v, number >> (LIGHT_LAMPS - 1 - n) & 1 ? 255 : 8);
}

/* A worn neon tube: it hums, goes out and struggles on again. n: ticks until the next fault. */
static void neon(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t ticks = due(s, 45); ticks; ticks--) {
        if (--s->n[0] < -22) s->n[0] = 40 + dice(s) / 2;
        s->n[1] = s->n[0] < 0 ? (dice(s) < 90 ? 255 : 15) : 225 + dice(s) / 9;
    }
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = look(v, (uint8_t)s->n[1]);
}

/* An electric arc and hot metal that cools down. n: how long the arc burns or rests, whether it burns. */
static void welding(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t ticks = due(s, 30); ticks; ticks--) {
        if (--s->n[0] <= 0) {
            s->n[1] = !s->n[1];
            s->n[0] = (s->n[1] ? 12 : 25) + dice(s) / 6;
        }
        for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
            s->tint[n]  = s->n[1] ? dice(s) : 0;
            s->level[n] = s->n[1] ? plus(s->level[n], 9) : less(s->level[n], 3);
        }
    }
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) {
        out[n] = light_sum(light_glow(scale(s->level[n], 170), 0), light_hsv(150, 90, s->tint[n]));
    }
}

/* Three colours chosen by the user. */
static void own(light_lamp_state *s, const view *v, light_rgb *out) {
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = v->own ? v->own[n] : look(v, 255);
}

#define LAMP_ENTRY(name) name,
static lamp *const lamps[LIGHT_LAMP_COUNT] = {LIGHT_LAMP_MODES(LAMP_ENTRY)};

void light_lamp_start(light_lamp_state *s, uint8_t mode, uint32_t seed) {
    uint8_t *raw = (uint8_t *)s;
    for (uint8_t i = 0; i < sizeof *s; i++) raw[i] = 0;
    s->mode = mode;
    s->seed = seed | 1;
}

void light_lamp_step(light_lamp_state *s, const light_facts *facts, light_look look, uint16_t passed, const light_rgb *near,
                     const light_rgb *own, light_rgb out[LIGHT_LAMPS]) {
    uint32_t grown = s->rest + (uint32_t)passed * (look.speed + 16);
    uint8_t  ticks = (uint8_t)((s->now + passed) / 16 - s->now / 16);
    view     v     = {facts, near, own, look};
    s->now += passed;
    s->t += grown / 128;
    s->rest = grown % 128;
    for (; ticks; ticks--) s->busy = less(s->busy, s->busy / 64 + (s->busy > 0));
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = (light_rgb){0, 0, 0};
    if (s->mode < LIGHT_LAMP_COUNT) lamps[s->mode](s, &v, out);
    for (uint8_t n = 0; n < LIGHT_LAMPS; n++) out[n] = light_dim(out[n], look.val);
}

void light_lamp_press(light_lamp_state *s) {
    s->pressed = s->now;
    s->busy    = plus(s->busy, 24);
    s->n[0] += s->mode == LIGHT_LAMP_answer;
}
