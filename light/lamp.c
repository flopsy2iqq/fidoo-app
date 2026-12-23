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

/* The colour of light n. The lights are asked for in turn, so the first one also moves the picture on. */
typedef ink lamp(light_lamp_state *s, const view *v, int n);

#define LOW (LIGHT_LAMPS - 1 - n) /* the number of the light counted from below */

/* How many steps the picture has to make now. */
static int due(light_lamp_state *s, int n, int every) { return n ? 0 : light_ticks(s->t, &s->next, every); }
static int dice(light_lamp_state *s) { return light_shake(&s->seed); }
static ink look(const view *v, int val) { return light_hsv(v->look.hue, v->look.sat, val); }

/* The battery: the lights go out from the top, the colour goes from green to red. Charging runs upwards. */
static ink charge(light_lamp_state *s, const view *v, int n) {
    int full = v->facts->battery, val = light_clamp((full * 3 - LOW * 100) * 5 / 2);
    if (v->facts->charging) val = most(val / 3, 255 - (int)((s->t / 4 - LOW * 60) & 255) * 2);
    else if (full < 15) val = scale(LOW ? val : most(val, 90), bump(s->t / 5));
    return light_hsv(full * 85 / 100, 255, val);
}

/* Three colours change places. */
static ink carousel(light_lamp_state *s, const view *v, int n) {
    return light_hsv(v->look.hue + (n + s->t / 450) % 3 * 85, 250, 255);
}

/* A heartbeat spreads from the middle. */
static ink pulse(light_lamp_state *s, const view *v, int n) {
    int p    = (s->t / 4 - (n == 1 ? 0 : 14)) & 255;
    int beat = p > 60 ? less(430, p * 4) : 255 - p * 4;
    return look(v, most(n == 1 ? beat : beat * 2 / 3, 8));
}

/* The flame of a candle: steady at the wick, restless at the tip. */
static ink candle(light_lamp_state *s, const view *v, int n) {
    int draught = light_noise(s->t, 7), puff = light_noise(s->t * 3, 90);
    int val     = n == 0 ? scale(light_sharp(draught), 60 + puff / 2) : n == 1 ? 130 + draught / 4 + puff / 5 : 200 + puff / 5;
    return light_hsv(16 + n * 4, 235 - n * 15, val);
}

static ink police(light_lamp_state *s, const view *v, int n) {
    int beat = s->t / 5 & 255, side = beat < 128 ? 0 : 2, flash = 255 - (beat & 63) * 4;
    return light_hsv(side * 84, 255, n == side ? flash : n == 1 ? flash / 5 : 0);
}

/* A light runs up and down with a tail. */
static ink comet(light_lamp_state *s, const view *v, int n) {
    int place = s->t / 320 & 3;
    for (int ticks = due(s, n, 16); ticks; ticks--) {
        for (int m = 0; m < LIGHT_LAMPS; m++) s->level[m] = less(s->level[m], 7);
    }
    if (n == (place == 3 ? 1 : place)) s->level[n] = 255;
    return look(v, scale(s->level[n], s->level[n]));
}

/* Colour rises from the bottom and sinks again, then comes the next one. */
static ink filling(light_lamp_state *s, const view *v, int n) {
    int p = s->t / 4 % 1024;
    return light_hsv(v->look.hue + s->t / 4096 * 40, v->look.sat, light_clamp((p < 512 ? p : 1023 - p) * 2 - LOW * 256));
}

/* Short sparks jump out of the dark. */
static ink sparks(light_lamp_state *s, const view *v, int n) {
    for (int ticks = due(s, n, 20); ticks; ticks--) {
        for (int m = 0; m < LIGHT_LAMPS; m++) s->level[m] = dice(s) < 9 ? 235 : less(s->level[m], 16);
    }
    return light_glow(s->level[n], v->look.hue);
}

/* How fast one types: green, yellow, red. */
static ink tempo(light_lamp_state *s, const view *v, int n) {
    for (int ticks = due(s, n, 20); ticks; ticks--) s->n[0] += light_limit(s->busy * 4 - s->n[0], 16);
    return light_hsv(n * 44, 250, most(light_clamp(s->n[0] - LOW * 256), 10));
}

/* Top: Caps Lock. Middle: the locked Win key. Bottom: the connection, blinking when the battery is low. */
static ink status(light_lamp_state *s, const view *v, int n) {
    static const uint8_t links[5] = {0, 88, 165, 140, 195};
    const light_facts   *f        = v->facts;
    if (n < 2) return light_hsv(0, n * 255, (n ? f->lock : f->caps) ? 255 : 7);
    if (f->battery < 15 && !f->charging) return light_hsv(0, 255, s->t / 500 & 1 ? 255 : 0);
    return light_hsv(links[f->link], f->link ? 250 : 0, 150);
}

/* Every key press flashes in the next colour. */
static ink answer(light_lamp_state *s, const view *v, int n) {
    uint32_t past = s->now - s->pressed;
    int      fade = s->n[0] && past < 600 ? (n == 1 ? 290 : 230) - (int)past / 2 : 0;
    return light_hsv(v->look.hue + s->n[0] * 23, v->look.sat, most(least(fade, 255), 8));
}

/* The keys next to it go on in the indicator. */
static ink mirror(light_lamp_state *s, const view *v, int n) { return v->near ? light_take(&v->near[n]) : look(v, 120); }

/* The user's text in Morse code: the middle light for a dot, all three for a dash.
 * n: the letter, the sign in it, whether it is lit, how long it stays so. */
static ink morse(light_lamp_state *s, const view *v, int n) {
    for (int ticks = due(s, n, 170); ticks; ticks--) {
        int code, signs = 0;
        if (--s->n[3] > 0) continue;
        if (s->n[0] >= v->facts->length) s->n[0] = 0;
        code = v->facts->length ? light_text_morse(v->facts->text[s->n[0]]) : 0;
        while (code >> (signs + 1)) signs++;
        s->n[3] = 1;
        if (s->n[2]) {
            s->n[2] = 0;
            if (++s->n[1] < signs) continue;
            s->n[1] = 0;
            s->n[3] = ++s->n[0] < v->facts->length ? 3 : 9;
        } else if (signs) {
            s->n[2] = 1 + (code >> (signs - 1 - s->n[1]) & 1);
            s->n[3] = s->n[2] * 2 - 1;
        } else {
            s->n[0]++;
            s->n[3] = 4;
        }
    }
    return look(v, s->n[2] == 2 || (s->n[2] && n == 1) ? 255 : 5);
}

static ink traffic(light_lamp_state *s, const view *v, int n) {
    int  p  = s->t % 9500;
    bool on = n == 0 ? p < 4000 : n == 1 ? (p >= 3000 && p < 4000) || p >= 8500 : p >= 4000 && (p < 7000 || (p < 8500 && (p / 250 & 1)));
    return light_hsv(n * 46, 255, on ? 255 : 7);
}

/* The pendulum of a metronome, 120 beats a minute at the usual speed. Every fourth beat is stronger. */
static ink metronome(light_lamp_state *s, const view *v, int n) {
    int beat = s->t / 500, past = s->t % 500, fade = light_clamp(255 - past * 3 / 4);
    if (n == (beat & 1) * 2) return look(v, most(fade, 8));
    if (n != 1) return look(v, 8);
    return beat & 3 ? look(v, most(90 - bare(past - 250), 5)) : light_hsv(40, 30, fade);
}

/* The sky after sunset, slowly flowing from orange to violet. */
static ink sunset(light_lamp_state *s, const view *v, int n) {
    return light_hsv(175 + n * 36 + light_noise(s->t / 9, n * 90) / 6, 225, 150 + light_noise(s->t / 7 + 5000, n * 120) * 2 / 5);
}

/* The lights of an aircraft: steady red and green at the wings, a double white flash between them. */
static ink aircraft(light_lamp_state *s, const view *v, int n) {
    int p = s->t % 1400;
    if (n == 1) return light_hsv(0, 0, p < 60 || (p > 170 && p < 230) ? 255 : 0);
    return light_hsv(n * 44, 255, 150);
}

/* A slot machine: the reels stop one after another, three of a kind win.
 * n: ticks since the lever was pulled. tint: the colours. */
static ink slots(light_lamp_state *s, const view *v, int n) {
    bool stopped = s->n[0] >= 18 + n * 14;
    for (int ticks = due(s, n, 70); ticks; ticks--) {
        s->n[0] = (s->n[0] + 1) % 86;
        for (int m = 0; m < LIGHT_LAMPS; m++) {
            if (s->n[0] < 18 + m * 14) s->tint[m] = dice(s) & 192;
        }
    }
    if (s->n[0] > 46 && s->n[0] & 2 && s->tint[0] == s->tint[1] && s->tint[1] == s->tint[2]) return light_hsv(s->tint[n], 250, 20);
    return light_hsv(s->tint[n], 250, stopped ? 255 : 110);
}

/* Counts seconds in binary, the lowest digit at the bottom. */
static ink counter(light_lamp_state *s, const view *v, int n) { return look(v, s->t / 1000 >> LOW & 1 ? 255 : 8); }

/* A worn neon tube: it hums, goes out and struggles on again. n: ticks until the next fault, the brightness. */
static ink neon(light_lamp_state *s, const view *v, int n) {
    for (int ticks = due(s, n, 45); ticks; ticks--) {
        if (--s->n[0] < -22) s->n[0] = 40 + dice(s) / 2;
        s->n[1] = s->n[0] >= 0 ? 225 + dice(s) / 9 : dice(s) < 90 ? 255 : 15;
    }
    return look(v, s->n[1]);
}

/* An electric arc and hot metal that cools down. n: how long the arc burns or rests, whether it burns. */
static ink welding(light_lamp_state *s, const view *v, int n) {
    for (int ticks = due(s, n, 30); ticks; ticks--) {
        if (--s->n[0] <= 0) {
            s->n[1] = !s->n[1];
            s->n[0] = (s->n[1] ? 12 : 25) + dice(s) / 6;
        }
        for (int m = 0; m < LIGHT_LAMPS; m++) {
            s->tint[m]  = s->n[1] ? dice(s) : 0;
            s->level[m] = s->n[1] ? least(s->level[m] + 6, 170) : less(s->level[m], 2);
        }
    }
    return light_add(light_glow(s->level[n], 0), 150, 90, s->tint[n]);
}

/* Three colours chosen by the user. */
static ink own(light_lamp_state *s, const view *v, int n) { return v->own ? light_take(&v->own[n]) : look(v, 255); }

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
    int      ticks = (s->now + passed) / 16 - s->now / 16;
    view     v     = {facts, near, own, look};
    s->now += passed;
    s->t += grown / 128;
    s->rest = grown % 128;
    for (; ticks; ticks--) s->busy = less(s->busy, s->busy / 64 + 1);
    for (int n = 0; n < LIGHT_LAMPS; n++) {
        light_give(&out[n], s->mode < LIGHT_LAMP_COUNT ? light_dim(lamps[s->mode](s, &v, n), look.val) : 0);
    }
}

void light_lamp_press(light_lamp_state *s) {
    s->pressed = s->now;
    s->busy    = light_plus(s->busy, 24);
    s->n[0] += s->mode == LIGHT_LAMP_answer;
}
