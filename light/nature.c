/* Modes that imitate nature.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Tongues of fire rise from the bottom row and tear off near the top. */
static light_rgb flame(light_state *s, spot k, uint8_t i) {
    uint8_t slow = light_noise(k->x * 9, k->y * 9 + s->t / 2);
    uint8_t fast = light_noise(k->x * 21 + 4000, k->y * 16 + s->t);
    int16_t heat = k->y * 9 / 2 - 40 + (slow + fast - 256) * 3 / 4;
    return light_glow(clamp(heat), s->look.hue);
}
const light_mode light_flame = {flame, 0, 0};

/* Curtains of light sway: green at the hem, violet at the top. */
static light_rgb aurora(light_state *s, spot k, uint8_t i) {
    uint8_t veil = light_noise(k->x * 6 + light_wave((uint8_t)(s->t / 40 + k->y)) * 2, s->t / 7);
    uint8_t rays = light_noise(k->x * 26 + s->t / 4, s->t / 5 + 9000);
    uint8_t v    = scale(light_sharp(veil), (uint8_t)(100 + rays * 155 / 255));
    return light_hsv((uint8_t)(196 - k->y * 2 + veil / 12), 235, most(v, 7));
}
const light_mode light_aurora = {aurora, 0, 0};

/* Waves run up a beach on the right, leave foam and wet sand and roll back. */
static light_rgb surf(light_state *s, spot k, uint8_t i) {
    uint8_t beat   = (uint8_t)(s->t / 18);
    bool    rises  = (uint8_t)(beat + 64) < 128;
    int16_t front  = 78 + light_wave(beat) / 2 + light_noise(k->y * 14, s->t / 3) / 8;
    int16_t depth  = front - k->x;
    if (depth <= 0) return light_hsv(27, 185, k->x < 210 ? 48 : 95);
    if (depth < 16) return light_hsv(140, 45, rises ? 255 : 130);
    return light_hsv((uint8_t)(144 + least(clamp(depth / 7), 22)), 235, (uint8_t)(70 + light_noise(k->x * 14 - s->t / 3, k->y * 22) / 2));
}
const light_mode light_surf = {surf, 0, 0};

/* Big soft drops rise and sink, melt together and part again. */
static void lava_step(light_state *s) {
    for (uint8_t n = 0; n < 6; n++) {
        s->dots[n].x = 16 + n * 38 + light_wave((uint8_t)(s->t / (90 + n * 9) + n * 91)) / 7;
        s->dots[n].y = light_wave((uint8_t)(s->t / (46 + n * 11) + n * 47)) / 4;
    }
}
static light_rgb lava(light_state *s, spot k, uint8_t i) {
    uint16_t sum = 0;
    uint8_t  heat;
    for (uint8_t n = 0; n < 6; n++) sum += light_near(k, s->dots[n].x, s->dots[n].y, 6);
    heat = least(clamp(sum), 236);
    return light_glow(most(scale(heat, heat), 12), s->look.hue);
}
const light_mode light_lava = {lava, lava_step, 0};

/* Flakes drift down and pile up on the lowest row, where they slowly melt. */
static void snow_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 25); ticks; ticks--) {
        for (uint8_t n = 0; n < 11; n++) {
            light_dot *d = &s->dots[n];
            if (!d->life) {
                d->x    = FINE(light_pick(s, 224));
                d->y    = s->fresh ? FINE(light_pick(s, 60)) : -FINE(2 + light_pick(s, 40));
                d->vy   = 10 + light_pick(s, 11);
                d->life = 1;
            }
            d->y += d->vy;
            d->x += (light_noise(d->y / 4, n * 777) - 128) / 9;
            if (d->y > FINE(57)) {
                uint8_t i   = light_nearest(s, WHOLE(d->x), 58);
                s->cells[i] = plus(s->cells[i], 95);
                d->life     = 0;
            }
        }
        if (++s->n[0] % 6 == 0) {
            for (uint8_t i = 0; i < s->board->keys; i++) s->cells[i] = less(s->cells[i], 1);
        }
    }
}
static light_rgb snow(light_state *s, spot k, uint8_t i) {
    uint8_t v = s->cells[i];
    for (uint8_t n = 0; n < 11; n++) v = most(v, light_near_dot(k, &s->dots[n], 16));
    return light_sum(light_hsv(166, 235, (uint8_t)(14 + k->y / 3)), light_hsv(148, 35, v));
}
const light_mode light_snow = {snow, snow_step, 0};

/* Rain under dark clouds, now and then a bolt of lightning that strikes the same way two or three times.
 * n: brightness of the flash, ticks until the next one, strikes left. tints: the way of the bolt. */
static void storm_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 30); ticks; ticks--) {
        s->n[0] = s->n[0] > 30 ? s->n[0] - 30 : 0;
        if (s->n[1]-- > 0) continue;
        if (s->n[2] > 0) {
            s->n[2]--;
        } else {
            int16_t x = 20 + light_pick(s, 185);
            for (uint8_t row = 0; row < s->board->rows; row++) {
                s->tints[row] = clamp(x);
                x += light_pick(s, 45) - 22;
            }
            s->n[2] = 1 + light_pick(s, 3);
        }
        s->n[0] = 255;
        s->n[1] = s->n[2] ? 4 + light_pick(s, 6) : 50 + light_pick(s, 120);
    }
}
static light_rgb storm(light_state *s, spot k, uint8_t i) {
    uint8_t   behind = (uint8_t)(s->t / 4 + light_hash(k->from, 3) - k->y * 2);
    uint8_t   rain   = behind < 60 ? 210 - behind * 7 / 2 : 0;
    uint8_t   cloud  = k->row == 0 ? 20 + light_noise(k->x * 10 + s->t / 8, 0) / 5 : 7;
    light_rgb c      = light_hsv(160, 190, most(rain, cloud));
    if (s->n[0]) {
        uint8_t bolt = light_near(k, s->tints[k->row], k->y, 13);
        c            = light_sum(c, light_hsv(170, 70, scale((uint8_t)s->n[0], most(bolt, 60))));
    }
    return c;
}
const light_mode light_storm = {storm, storm_step, 0};

/* A few soft lights wander about a dark meadow and go out for a while. */
static void fireflies_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 40); ticks; ticks--) {
        for (uint8_t n = 0; n < 9; n++) {
            light_dot *d = &s->dots[n];
            if (s->fresh) {
                d->x    = FINE(light_pick(s, 224));
                d->y    = FINE(light_pick(s, 64));
                d->hue  = 44 + light_pick(s, 26);
                d->life = light_random(s);
            }
            d->vx = limit(d->vx + light_pick(s, 7) - 3, 18);
            d->vy = limit(d->vy + light_pick(s, 5) - 2, 9);
            if (d->x < 0) d->vx = 9;
            if (d->x > FINE(224)) d->vx = -9;
            if (d->y < FINE(4)) d->vy = 5;
            if (d->y > FINE(60)) d->vy = -5;
            d->x += d->vx;
            d->y += d->vy;
            d->life += 2 + n % 3;
        }
        s->fresh = 0;
    }
}
static light_rgb fireflies(light_state *s, spot k, uint8_t i) {
    light_rgb c = light_hsv(88, 255, 7);
    for (uint8_t n = 0; n < 9; n++) {
        const light_dot *d    = &s->dots[n];
        uint8_t          glow = less(light_wave(d->life), 100);
        c                     = light_sum(c, light_hsv(d->hue, 225, scale(light_near_dot(k, d, 11), plus(glow, glow / 2))));
    }
    return c;
}
const light_mode light_fireflies = {fireflies, fireflies_step, 0};

/* The sun rises, crosses the sky and sets, then comes the moon with the stars. */
static light_rgb day(light_state *s, spot k, uint8_t i) {
    uint8_t   p     = (uint8_t)(s->t / 110);
    uint8_t   high  = light_wave(p);
    uint8_t   walk  = p & 127;
    uint8_t   dusk  = less(255, (uint8_t)least(clamp(bare(high - 138) * 5), 255));
    uint8_t   disc  = light_near(k, walk * 7 / 4, 68 - (light_wave(walk) - 128) / 2, 9);
    light_rgb sky   = light_mix(light_hsv(168, 255, 16), light_hsv(142, 165, 180), clamp((high - 120) * 4));
    sky             = light_mix(sky, light_hsv((uint8_t)(246 + k->y / 3), 245, 230), scale(dusk, clamp(k->y * 4)));
    if (p < 128) return light_mix(sky, light_hsv(36, 150, 255), disc);
    if (light_hash(i, 5) > 185) {
        uint8_t star = scale(light_noise(s->t / 3, i * 311), clamp((118 - high) * 4));
        sky          = light_sum(sky, light_hsv(150, 60, star / 2));
    }
    return light_mix(sky, light_hsv(150, 25, 210), disc);
}
const light_mode light_day = {day, 0, 0};

/* Fish with bright bodies swim to and fro in shimmering water, bubbles go up. */
static void aquarium_step(light_state *s) {
    static const uint8_t colours[4] = {12, 34, 232, 22};
    for (uint8_t ticks = light_due(s, 25); ticks; ticks--) {
        for (uint8_t n = 0; n < 7; n++) {
            light_dot *d    = &s->dots[n];
            bool       fish = n < 4;
            if (!d->life) {
                bool left = light_random(s) & 1;
                d->life   = 1;
                d->hue    = fish ? colours[n] : 0;
                d->x      = FINE(!fish || s->fresh ? light_pick(s, 224) : left ? -24 : 248);
                d->y      = fish ? FINE(8 + light_pick(s, 48)) : FINE(66 + light_pick(s, 90));
                d->vx     = fish ? (left ? 1 : -1) * (12 + light_pick(s, 20)) : 0;
                d->vy     = fish ? 0 : -16 - light_pick(s, 14);
            }
            d->x += d->vx;
            d->y += fish ? (light_wave((uint8_t)(s->t / 9 + n * 70)) - 128) / 24 : d->vy;
            if (d->x < -FINE(26) || d->x > FINE(250) || d->y < -FINE(6)) d->life = 0;
        }
    }
}
static light_rgb aquarium(light_state *s, spot k, uint8_t i) {
    uint8_t   shine = light_noise(k->x * 13 + s->t / 5, k->y * 16 - s->t / 9);
    light_rgb c     = light_hsv((uint8_t)(134 + k->y / 4), 245, (uint8_t)(26 + shine / 4));
    for (uint8_t n = 0; n < 7; n++) {
        const light_dot *d = &s->dots[n];
        if (n < 4) {
            uint8_t body = light_near_dot(k, d, 14);
            uint8_t tail = light_near(k, WHOLE(d->x) + (d->vx > 0 ? -15 : 15), WHOLE(d->y), 16) / 2;
            c            = light_mix(c, light_hsv(d->hue, 235, 255), most(body, tail));
        } else {
            c = light_mix(c, light_hsv(128, 60, 200), light_near_dot(k, d, 20));
        }
    }
    return c;
}
const light_mode light_aquarium = {aquarium, aquarium_step, 0};

/* A mountain with a glowing crater throws out sparks, lava runs down its sides. */
static void volcano_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 25); ticks; ticks--) {
        uint8_t power = light_noise(s->t / 6, 50);
        for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
            light_dot *d = &s->dots[n];
            if (d->life) {
                d->x += d->vx;
                d->y += d->vy;
                d->vy += 3;
                d->life = d->y > FINE(70) ? 0 : less(d->life, 3);
            } else if (light_random(s) < power / 12) {
                d->x    = FINE(112);
                d->y    = FINE(26);
                d->vx   = light_pick(s, 71) - 35;
                d->vy   = -30 - light_pick(s, 34);
                d->life = 255;
            }
        }
    }
}
static light_rgb volcano(light_state *s, spot k, uint8_t i) {
    int16_t   side = bare(k->x - 112);
    light_rgb c    = light_hsv(248, 255, (uint8_t)(8 + k->y / 5));
    uint8_t   heat = light_near(k, 112, 28, 9);
    if (side < (k->y - 20) * 2) {
        uint8_t flow = light_noise(k->x * 17, k->y * 12 - s->t / 4);
        c            = light_hsv(12, 210, 13);
        heat         = most(heat, less(flow, 120) * 3 / 2);
    }
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        if (s->dots[n].life) heat = most(heat, scale(light_near_dot(k, &s->dots[n], 15), s->dots[n].life));
    }
    return light_sum(c, light_glow(heat, s->look.hue));
}
const light_mode light_volcano = {volcano, volcano_step, 0};
