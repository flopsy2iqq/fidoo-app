/* Modes about space.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* A few dim stars that shimmer behind the main picture. */
static uint8_t star(const light_state *s, uint8_t i) {
    return light_hash(i, 9) > 205 ? light_noise(s->t / 4, i * 401) / 4 : 0;
}

/* Meteors cross the sky to the lower left and leave long tails. */
static void meteors_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < 4; n++) {
            light_dot *d = &s->dots[n];
            if (d->life) {
                d->x += d->vx;
                d->y += d->vy;
                if (d->y > FINE(112) || d->x < -FINE(90)) d->life = 0;
            } else if (light_random(s) < 6) {
                d->x    = FINE(60 + light_pick(s, 255));
                d->y    = -FINE(8);
                d->vx   = -34 - light_pick(s, 44);
                d->vy   = -d->vx / 2;
                d->hue  = light_pick(s, 30);
                d->life = 1;
            }
        }
    }
}
static light_rgb meteors(light_state *s, spot k, uint8_t i) {
    light_rgb c = light_hsv(150, 90, star(s, i));
    for (uint8_t n = 0; n < 4; n++) {
        const light_dot *d = &s->dots[n];
        int16_t          dx, dy, behind, aside;
        if (!d->life) continue;
        dx     = k->x - WHOLE(d->x);
        dy     = k->y - WHOLE(d->y);
        behind = (int16_t)((dx * 57 - dy * 29) / 64);
        aside  = (int16_t)(bare(dx * 29 + dy * 57) / 64);
        if (behind < -9) continue;
        c = light_sum(c, light_hsv((uint8_t)(s->look.hue + d->hue), behind < 9 ? s->look.sat / 4 : s->look.sat,
                                   scale(clamp(255 - bare(behind) * 3), clamp(280 - aside * 24))));
    }
    return c;
}
const light_mode light_meteors = {meteors, meteors_step, 0};

/* Matter falls towards the middle, faster and faster, and vanishes behind a burning ring.
 * dots: vx is the distance, vy the angle. */
static void hole_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
            light_dot *d = &s->dots[n];
            uint8_t    r, a;
            if (d->vx < FINE(20)) {
                d->vx = FINE(s->fresh ? 22 + light_pick(s, 100) : 118);
                d->vy = (int16_t)(light_random(s) << 8);
            }
            r = (uint8_t)WHOLE(d->vx);
            d->vx -= 9 + 260 / (r + 8);
            d->vy = (int16_t)(d->vy + 19600 / (r + 6));
            a     = (uint8_t)((uint16_t)d->vy >> 8);
            d->x  = 112 + (light_wave(a + 64) - 128) * r / 127;
            d->y  = 32 + (light_wave(a) - 128) * r / 290;
        }
    }
}
static light_rgb hole(light_state *s, spot k, uint8_t i) {
    uint8_t r    = light_far(k->x - 112, (k->y - 32) * 2);
    uint8_t heat = 0;
    if (r < 24) return (light_rgb){0, 0, 0};
    for (uint8_t n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d = &s->dots[n];
        heat               = most(heat, scale(light_near(k, d->x, d->y, 17), clamp(300 - d->vx / 14)));
    }
    if (r < 50) heat = most(heat, scale(clamp(255 - (r - 24) * 9), 150 + light_wave((uint8_t)(light_turn(k->x - 112, k->y - 32) - s->t / 5)) * 2 / 5));
    return light_sum(light_glow(heat, s->look.hue), light_hsv(170, 120, star(s, i) / 2));
}
const light_mode light_hole = {hole, hole_step, 0};

/* Four planets with short trails circle a star, the inner ones faster. */
static void orbits_step(light_state *s) {
    static const uint8_t wide[4] = {30, 56, 82, 106}, tall[4] = {11, 18, 24, 29}, slow[4] = {7, 13, 21, 33};
    for (uint8_t n = 0; n < 12; n++) {
        uint8_t p = n / 3, a = (uint8_t)(s->t / slow[p] + p * 73 - (n % 3) * 9);
        s->dots[n].x = 112 + (light_wave(a + 64) - 128) * wide[p] / 127;
        s->dots[n].y = 32 + (light_wave(a) - 128) * tall[p] / 127;
    }
}
static light_rgb orbits(light_state *s, spot k, uint8_t i) {
    static const uint8_t colours[4] = {145, 12, 92, 205};
    light_rgb            c          = light_hsv(160, 100, star(s, i) / 2);
    c = light_sum(c, light_hsv(30, 190, light_near(k, 112, 32, (uint8_t)(9 + light_noise(s->t, 0) / 90))));
    for (uint8_t n = 0; n < 12; n++) {
        uint8_t v = light_near(k, s->dots[n].x, s->dots[n].y, 15);
        c         = light_sum(c, light_hsv(colours[n / 3], 230, v >> (n % 3 * 3 / 2)));
    }
    return c;
}
const light_mode light_orbits = {orbits, orbits_step, 0};

/* Stars rush past from the middle to the edges, now slower, now faster.
 * dots: vx is the distance, vy the angle. */
static void warp_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        uint8_t boost = 30 + light_sharp(light_noise(s->t / 10, 77)) / 2;
        for (uint8_t n = 0; n < 13; n++) {
            light_dot *d = &s->dots[n];
            uint8_t    r;
            if (d->vx == 0 || d->vx > FINE(150)) {
                d->vx = FINE(2 + light_pick(s, s->fresh ? 100 : 16));
                d->vy = light_random(s);
            }
            d->vx += (d->vx / 10 + 10) * boost / 64;
            r    = clamp(WHOLE(d->vx));
            d->x = (light_wave((uint8_t)(d->vy + 64)) - 128) * r / 127;
            d->y = (light_wave((uint8_t)d->vy) - 128) * r / 200;
        }
        s->n[0] = boost;
    }
}
static light_rgb warp(light_state *s, spot k, uint8_t i) {
    uint8_t   stretch = (uint8_t)(230 - s->n[0]);
    light_rgb c       = light_hsv(s->look.hue, s->look.sat, light_near(k, 112, 32, 8) / 5);
    for (uint8_t n = 0; n < 13; n++) {
        const light_dot *d    = &s->dots[n];
        uint8_t          v    = clamp(WHOLE(d->vx) * 4);
        uint8_t          head = light_near(k, 112 + d->x, 32 + d->y, 15);
        uint8_t          body = light_near(k, 112 + d->x * stretch / 256, 32 + d->y * stretch / 256, 15);
        c = light_sum(c, light_hsv(s->look.hue, s->look.sat / 5, scale(head, v)));
        c = light_sum(c, light_hsv(s->look.hue, s->look.sat, scale(body, v / 2)));
    }
    return c;
}
const light_mode light_warp = {warp, warp_step, 0};

/* The moon slides over the sun: the day goes dark and the corona flares up. */
static light_rgb eclipse(light_state *s, spot k, uint8_t i) {
    int16_t   off   = ((uint8_t)(s->t / 80) - 128) * 3 / 4;
    uint8_t   cover = clamp(255 - bare(off) * 5);
    uint8_t   r     = light_far(k->x - 112, k->y - 32);
    light_rgb sky   = light_hsv((uint8_t)(146 + cover / 16), 200, (uint8_t)(8 + scale(150, 255 - cover)));
    if (r < 29) {
        if (light_far(k->x - 112 - off, k->y - 32) < 28) return (light_rgb){0, 0, 0};
        return light_hsv((uint8_t)(34 - cover / 16), 150, 255);
    }
    if (cover > 200) sky = light_sum(sky, light_hsv(150, 60, star(s, i)));
    {
        uint8_t rays = light_noise(light_turn(k->x - 112, k->y - 32) * 12, s->t / 3);
        uint8_t v    = scale(clamp(255 - (r - 29) * 4), 110 + rays * 145 / 255);
        return light_sum(sky, light_hsv((uint8_t)(150 - (255 - cover) / 2), 70, scale(v, most(cover, 60))));
    }
}
const light_mode light_eclipse = {eclipse, 0, 0};

/* A star swells and beats faster, falls in on itself and blows up into a cooling cloud. */
static light_rgb nova(light_state *s, spot k, uint8_t i) {
    uint32_t  beat = s->t / 38;
    uint8_t   p    = (uint8_t)beat, turn = light_hash((uint8_t)(beat >> 8), 1);
    uint8_t   r    = light_far(k->x - 112, k->y - 32);
    light_rgb c    = light_hsv(150, 90, star(s, i));
    if (p < 150) {
        uint8_t size = 9 + p / 7 + light_wave((uint8_t)(p * p / 24)) / 34;
        return light_sum(c, light_hsv((uint8_t)(28 + p / 12), (uint8_t)(230 - p), clamp((size - r) * 14 + 120)));
    }
    if (p < 164) return light_sum(c, light_hsv(150, 40, clamp(((164 - p) * 2 - r) * 20 + 200)));
    {
        int16_t edge  = (p - 164) * 5;
        uint8_t ring  = clamp(255 - bare(r - edge) * 7);
        uint8_t cloud = light_sharp(light_noise(k->x * 9 + s->t / 9, k->y * 14 + turn * 99));
        uint8_t fade  = (uint8_t)((255 - p) * 5 / 2);
        if (r < edge) c = light_sum(c, light_hsv((uint8_t)(turn + cloud / 4 + r / 3), 235, scale(most(cloud, 40), fade)));
        return light_sum(c, light_hsv(turn, 60, scale(ring, most(fade, 90))));
    }
}
const light_mode light_nova = {nova, 0, 0};
