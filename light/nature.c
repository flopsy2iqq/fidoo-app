/* Modes that imitate nature.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Tongues of fire rise from the bottom row and tear off near the top. */
static ink flame(light_state *s, spot k, int i) {
    int slow = light_noise(k->x * 9, k->y * 9 + s->t / 2);
    int fast = light_noise(k->x * 21 + 4000, k->y * 16 + s->t);
    return light_glow(light_clamp(k->y * 9 / 2 - 232 + (slow + fast) * 3 / 4), s->look.hue);
}
const light_mode light_flame = {flame, 0, 0, 0};

/* Curtains of light sway: green at the hem, violet at the top. */
static ink aurora(light_state *s, spot k, int i) {
    int veil = light_noise(k->x * 6 + light_wave(s->t / 40 + k->y) * 2, s->t / 7);
    int rays = light_noise(k->x * 26 + s->t / 4, s->t / 5 + 9000);
    return light_hsv(196 - k->y * 2 + veil / 12, 235, most(scale(light_sharp(veil), 100 + scale(rays, 155)), 7));
}
const light_mode light_aurora = {aurora, 0, 0, 0};

/* Waves run up a beach on the right, leave foam and wet sand and roll back. */
static ink surf(light_state *s, spot k, int i) {
    int beat  = s->t / 18;
    int depth = 78 + light_wave(beat) / 2 + light_noise(k->y * 14, s->t / 3) / 8 - k->x;
    if (depth <= 0) return light_hsv(27, 185, k->x < 210 ? 48 : 95);
    if (depth < 16) return light_hsv(140, 45, (beat + 64) & 128 ? 130 : 255);
    return light_hsv(144 + least(depth / 7, 22), 235, 70 + light_noise(k->x * 14 - s->t / 3, k->y * 22) / 2);
}
const light_mode light_surf = {surf, 0, 0, 0};

/* Big soft drops rise and sink, melt together and part again. */
static void lava_step(light_state *s) {
    for (int n = 0; n < 6; n++) {
        s->dots[n].x = 16 + n * 38 + light_wave(s->t / (90 + n * 9) + n * 91) / 7;
        s->dots[n].y = light_wave(s->t / (46 + n * 11) + n * 47) / 4;
    }
}
static ink lava(light_state *s, spot k, int i) {
    int heat = 0;
    for (int n = 0; n < 6; n++) heat += light_near(k, s->dots[n].x, s->dots[n].y, 6);
    heat = least(heat, 236);
    return light_glow(most(scale(heat, heat), 12), s->look.hue);
}
const light_mode light_lava = {lava, lava_step, 0, 0};

/* Flakes drift down and pile up on the lowest row, where they slowly melt. */
static void snow_step(light_state *s) {
    for (int n = 0; n < 11; n++) {
        light_dot *d = &s->dots[n];
        if (!d->life) {
            d->x    = FINE(light_pick(s, 224));
            d->y    = s->fresh ? FINE(light_pick(s, 60)) : -FINE(2 + light_pick(s, 40));
            d->vy   = 10 + light_pick(s, 11);
            d->life = 1;
        }
        d->vx = (light_noise(d->y / 4, n * 777) - 128) / 9;
        light_fly(d);
        if (d->y > FINE(57)) {
            int i       = light_nearest(s, WHOLE(d->x), 58);
            s->cells[i] = light_plus(s->cells[i], 95);
            d->life     = 0;
        }
    }
    if (++s->n[0] % 6 == 0) light_fade(s->cells, 1);
}
static ink snow(light_state *s, spot k, int i) {
    int v = s->cells[i];
    for (int n = 0; n < 11; n++) v = most(v, light_near_dot(k, &s->dots[n], 16));
    return light_add(light_hsv(166, 235, 14 + k->y / 3), 148, 35, v);
}
const light_mode light_snow = {snow, snow_step, 0, 25};

/* Rain under dark clouds, now and then a bolt of lightning that strikes the same way two or three times.
 * n: brightness of the flash, ticks until the next one, strikes left. tints: the way of the bolt. */
static void storm_step(light_state *s) {
    s->n[0] = less(s->n[0], 30);
    if (s->n[1]-- > 0) return;
    if (s->n[2]) {
        s->n[2]--;
    } else {
        int x = 20 + light_pick(s, 185);
        for (int row = 0; row < s->board->rows; row++) {
            s->tints[row] = light_clamp(x);
            x += light_pick(s, 45) - 22;
        }
        s->n[2] = 1 + light_pick(s, 3);
    }
    s->n[0] = 255;
    s->n[1] = s->n[2] ? 4 + light_pick(s, 6) : 50 + light_pick(s, 120);
}
static ink storm(light_state *s, spot k, int i) {
    int behind = (s->t / 4 + light_hash(k->from, 3) - k->y * 2) & 255;
    int cloud  = k->row ? 7 : 20 + light_noise(k->x * 10 + s->t / 8, 0) / 5;
    ink c      = light_hsv(160, 190, most(less(210, behind * 7 / 2), cloud));
    return light_add(c, 170, 70, scale(s->n[0], most(light_near(k, s->tints[k->row], k->y, 13), 60)));
}
const light_mode light_storm = {storm, storm_step, 0, 30};

/* A few soft lights wander about a dark meadow and go out for a while. */
static void fireflies_step(light_state *s) {
    for (int n = 0; n < 9; n++) {
        light_dot *d = &s->dots[n];
        if (s->fresh) {
            d->x    = FINE(light_pick(s, 224));
            d->y    = FINE(light_pick(s, 64));
            d->hue  = 44 + light_pick(s, 26);
            d->life = light_random(s);
        }
        d->vx = light_limit(d->vx + light_pick(s, 7) - 3, 18);
        d->vy = light_limit(d->vy + light_pick(s, 5) - 2, 9);
        if (d->x < 0) d->vx = 9;
        if (d->x > FINE(224)) d->vx = -9;
        if (d->y < FINE(4)) d->vy = 5;
        if (d->y > FINE(60)) d->vy = -5;
        light_fly(d);
        d->life += 2 + n % 3;
    }
}
static ink fireflies(light_state *s, spot k, int i) {
    ink c = light_hsv(88, 255, 7);
    for (int n = 0; n < 9; n++) {
        const light_dot *d    = &s->dots[n];
        int              glow = less(light_wave(d->life), 100);
        c                     = light_add(c, d->hue, 225, scale(light_near_dot(k, d, 11), glow * 3 / 2));
    }
    return c;
}
const light_mode light_fireflies = {fireflies, fireflies_step, 0, 40};

/* The sun rises, crosses the sky and sets, then comes the moon with the stars. */
static ink day(light_state *s, spot k, int i) {
    int p    = s->t / 110 & 255, walk = p & 127, high = light_wave(p);
    int disc = light_near(k, walk * 7 / 4, 132 - light_wave(walk) / 2, 9);
    int dusk = less(255, bare(high - 138) * 5);
    ink sky  = light_mix(light_hsv(168, 255, 16), light_hsv(142, 165, 180), light_clamp((high - 120) * 4));
    sky      = light_mix(sky, light_hsv(246 + k->y / 3, 245, 230), scale(dusk, least(k->y * 4, 255)));
    if (p < 128) return light_mix(sky, light_hsv(36, 150, 255), disc);
    if (light_hash(i, 5) > 185) {
        sky = light_add(sky, 150, 60, scale(light_noise(s->t / 3, i * 311), light_clamp((118 - high) * 4)) / 2);
    }
    return light_mix(sky, light_hsv(150, 25, 210), disc);
}
const light_mode light_day = {day, 0, 0, 0};

/* Fish with bright bodies swim to and fro in shimmering water, bubbles go up. */
static void aquarium_step(light_state *s) {
    static const uint8_t colours[4] = {12, 34, 232, 22};
    for (int n = 0; n < 7; n++) {
        light_dot *d = &s->dots[n];
        if (!d->life) {
            d->life = 1;
            d->x    = FINE(light_pick(s, 224));
            if (n < 4) {
                d->hue = colours[n];
                d->y   = FINE(8 + light_pick(s, 48));
                d->vx  = 12 + light_pick(s, 20);
                if (light_random(s) & 1) d->vx = -d->vx;
                if (!s->fresh) d->x = d->vx > 0 ? -FINE(24) : FINE(248);
            } else {
                d->y  = FINE(66 + light_pick(s, 90));
                d->vy = -16 - light_pick(s, 14);
            }
        }
        if (n < 4) d->vy = light_swing(s->t / 9 + n * 70, 5);
        light_fly(d);
        if (d->x < -FINE(26) || d->x > FINE(250) || d->y < -FINE(6)) d->life = 0;
    }
}
static ink aquarium(light_state *s, spot k, int i) {
    ink c = light_hsv(134 + k->y / 4, 245, 26 + light_noise(k->x * 13 + s->t / 5, k->y * 16 - s->t / 9) / 4);
    for (int n = 0; n < 7; n++) {
        const light_dot *d = &s->dots[n];
        if (n < 4) {
            int tail = light_near(k, WHOLE(d->x) + (d->vx > 0 ? -15 : 15), WHOLE(d->y), 16) / 2;
            c        = light_mix(c, light_hsv(d->hue, 235, 255), most(light_near_dot(k, d, 14), tail));
        } else {
            c = light_mix(c, light_hsv(128, 60, 200), light_near_dot(k, d, 20));
        }
    }
    return c;
}
const light_mode light_aquarium = {aquarium, aquarium_step, 0, 25};

/* A mountain with a glowing crater throws out sparks, lava runs down its sides. */
static void volcano_step(light_state *s) {
    int power = light_noise(s->t / 6, 50) / 12;
    for (int n = 0; n < LIGHT_DOTS; n++) {
        light_dot *d = &s->dots[n];
        if (d->life) {
            light_fly(d);
            d->vy += 3;
            d->life = d->y > FINE(70) ? 0 : less(d->life, 3);
        } else if (light_random(s) < power) {
            d->x    = FINE(112);
            d->y    = FINE(26);
            d->vx   = light_pick(s, 71) - 35;
            d->vy   = -30 - light_pick(s, 34);
            d->life = 255;
        }
    }
}
static ink volcano(light_state *s, spot k, int i) {
    ink c    = light_hsv(248, 255, 8 + k->y / 5);
    int heat = light_near(k, 112, 28, 9);
    if (bare(k->x - 112) < (k->y - 20) * 2) {
        c    = light_hsv(12, 210, 13);
        heat = most(heat, less(light_noise(k->x * 17, k->y * 12 - s->t / 4), 120) * 3 / 2);
    }
    for (int n = 0; n < LIGHT_DOTS; n++) heat = most(heat, scale(light_near_dot(k, &s->dots[n], 15), s->dots[n].life));
    return light_sum(c, light_glow(heat, s->look.hue));
}
const light_mode light_volcano = {volcano, volcano_step, 0, 25};
