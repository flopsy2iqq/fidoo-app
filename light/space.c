/* Modes about space.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* The night sky: a few dim stars that shimmer behind the main picture. */
static ink night(const light_state *s, int i) {
    return light_hsv(150, 90, light_hash(i, 9) > 205 ? light_noise(s->t / 4, i * 401) / 4 : 0);
}
/* How far a key is from the middle. */
static int radius(spot k) { return light_far(k->x - 112, k->y - 32); }

/* Meteors cross the sky to the lower left and leave long tails. */
static void meteors_step(light_state *s) {
    for (int n = 0; n < 4; n++) {
        light_dot *d = &s->dots[n];
        if (d->life) {
            light_fly(d);
            if (d->y > FINE(112) || d->x < -FINE(90)) d->life = 0;
        } else if (light_random(s) < 6) {
            d->x    = FINE(60 + light_random(s));
            d->y    = -FINE(8);
            d->vx   = -34 - light_pick(s, 44);
            d->vy   = -d->vx / 2;
            d->hue  = light_pick(s, 30);
            d->life = 1;
        }
    }
}
static ink meteors(light_state *s, spot k, int i) {
    ink c = night(s, i);
    for (int n = 0; n < 4; n++) {
        const light_dot *d  = &s->dots[n];
        int              dx = k->x - WHOLE(d->x), dy = k->y - WHOLE(d->y);
        int              behind = (dx * 57 - dy * 29) >> 6, aside = bare(dx * 29 + dy * 57) >> 6;
        if (!d->life || behind < -9) continue;
        c = light_add(c, s->look.hue + d->hue, behind < 9 ? s->look.sat / 4 : s->look.sat,
                      scale(light_clamp(255 - bare(behind) * 3), light_clamp(280 - aside * 24)));
    }
    return c;
}
const light_mode light_meteors = {meteors, meteors_step, 0, 20};

/* Matter falls towards the middle, faster and faster, and vanishes behind a burning ring.
 * dots: vx is the distance, vy the angle. */
static void hole_step(light_state *s) {
    for (int n = 0; n < LIGHT_DOTS; n++) {
        light_dot *d = &s->dots[n];
        int        r;
        if (d->vx < FINE(20)) {
            d->vx = FINE(s->fresh ? 22 + light_pick(s, 100) : 118);
            d->vy = light_random(s) << 8;
        }
        r = WHOLE(d->vx);
        d->vx -= 9 + 260 / (r + 8);
        d->vy += 19600 / (r + 6);
        d->x = 112 + light_swing((d->vy >> 8) + 64, r);
        d->y = 32 + light_swing(d->vy >> 8, r * 7 / 16);
    }
}
static ink hole(light_state *s, spot k, int i) {
    int r = light_far(k->x - 112, (k->y - 32) * 2), heat = 0;
    if (r < 24) return 0;
    if (r < 50) heat = scale(light_clamp(255 - (r - 24) * 9), 150 + scale(light_wave(light_turn(k->x - 112, k->y - 32) - s->t / 5), 102));
    for (int n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d = &s->dots[n];
        heat               = most(heat, scale(light_near(k, d->x, d->y, 17), light_clamp(300 - d->vx / 14)));
    }
    return light_sum(light_glow(heat, s->look.hue), night(s, i));
}
const light_mode light_hole = {hole, hole_step, 0, 20};

/* Four planets with short trails circle a star, the inner ones faster. */
static void orbits_step(light_state *s) {
    static const uint8_t wide[4] = {30, 56, 82, 106}, tall[4] = {11, 18, 24, 29}, slow[4] = {7, 13, 21, 33};
    for (int n = 0; n < 12; n++) {
        int p = n / 3, a = s->t / slow[p] + p * 73 - n % 3 * 9;
        s->dots[n].x = 112 + light_swing(a + 64, wide[p]);
        s->dots[n].y = 32 + light_swing(a, tall[p]);
    }
}
static ink orbits(light_state *s, spot k, int i) {
    static const uint8_t colours[4] = {145, 12, 92, 205};
    ink                  c          = light_add(night(s, i), 30, 190, light_near(k, 112, 32, 9 + light_noise(s->t, 0) / 90));
    for (int n = 0; n < 12; n++) {
        c = light_add(c, colours[n / 3], 230, light_near(k, s->dots[n].x, s->dots[n].y, 15) >> (n % 3 * 3 / 2));
    }
    return c;
}
const light_mode light_orbits = {orbits, orbits_step, 0, 0};

/* Stars rush past from the middle to the edges, now slower, now faster.
 * dots: vx is the distance, vy the angle. n: how short the tails are. */
static void warp_step(light_state *s) {
    int boost = 30 + light_sharp(light_noise(s->t / 10, 77)) / 2;
    s->n[0]   = 230 - boost;
    for (int n = 0; n < 13; n++) {
        light_dot *d = &s->dots[n];
        if (!d->vx || d->vx > FINE(150)) {
            d->vx = FINE(2 + light_pick(s, s->fresh ? 100 : 16));
            d->vy = light_random(s);
        }
        d->vx += (d->vx / 10 + 10) * boost / 64;
        d->x = light_swing(d->vy + 64, WHOLE(d->vx));
        d->y = light_swing(d->vy, WHOLE(d->vx) * 5 / 8);
    }
}
static ink warp(light_state *s, spot k, int i) {
    ink c = light_chosen(s, 0, light_near(k, 112, 32, 8) / 5);
    for (int n = 0; n < 13; n++) {
        const light_dot *d    = &s->dots[n];
        int              v    = least(d->vx / 8, 255);
        int              tail = light_near(k, 112 + (d->x * s->n[0] >> 8), 32 + (d->y * s->n[0] >> 8), 15);
        c = light_add(c, s->look.hue, s->look.sat / 5, scale(light_near(k, 112 + d->x, 32 + d->y, 15), v));
        c = light_sum(c, light_chosen(s, 0, scale(tail, v / 2)));
    }
    return c;
}
const light_mode light_warp = {warp, warp_step, 0, 20};

/* The moon slides over the sun: the day goes dark and the corona flares up. */
static ink eclipse(light_state *s, spot k, int i) {
    int off   = ((int)(s->t / 80 & 255) - 128) * 3 / 4;
    int cover = less(255, bare(off) * 5), r = radius(k), rays;
    ink sky   = light_hsv(146 + cover / 16, 200, 8 + scale(150, 255 - cover));
    if (r < 29) return light_far(k->x - 112 - off, k->y - 32) < 28 ? 0 : light_hsv(34 - cover / 16, 150, 255);
    if (cover > 200) sky = light_sum(sky, night(s, i));
    rays = 110 + scale(light_noise(light_turn(k->x - 112, k->y - 32) * 12, s->t / 3), 145);
    return light_add(sky, 22 + cover / 2, 70, scale(scale(light_clamp(371 - r * 4), rays), most(cover, 60)));
}
const light_mode light_eclipse = {eclipse, 0, 0, 0};

/* A star swells and beats faster, falls in on itself and blows up into a cooling cloud. */
static ink nova(light_state *s, spot k, int i) {
    uint32_t beat = s->t / 38;
    int      p = beat & 255, turn = light_hash(beat >> 8, 1), r = radius(k), edge, fade;
    ink      c = night(s, i);
    if (p < 150) return light_add(c, 28 + p / 12, 230 - p, light_clamp((9 + p / 7 + light_wave(p * p / 24) / 34 - r) * 14 + 120));
    if (p < 164) return light_add(c, 150, 40, light_clamp(((164 - p) * 2 - r) * 20 + 200));
    edge = (p - 164) * 5;
    fade = (255 - p) * 5 / 2;
    if (r < edge) {
        int cloud = light_sharp(light_noise(k->x * 9 + s->t / 9, k->y * 14 + turn * 99));
        c         = light_add(c, turn + cloud / 4 + r / 3, 235, scale(most(cloud, 40), fade));
    }
    return light_add(c, turn, 60, scale(light_clamp(255 - bare(r - edge) * 7), most(fade, 90)));
}
const light_mode light_nova = {nova, 0, 0, 0};
