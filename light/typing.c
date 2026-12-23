/* Modes that answer the keys.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Puts a dot on a key. */
static void sit(light_dot *d, spot k) {
    d->x    = FINE(k->x);
    d->y    = FINE(k->y);
    d->life = 255;
}
/* The next dot in turn. n: how many there have been. */
static light_dot *another(light_state *s) { return &s->dots[s->n[0]++ % LIGHT_DOTS]; }

/* A spark flies from key to key and draws a line behind it.
 * cells: the line, tints: its colours. n: where the spark flies to, its colour. */
static void trail_press(light_state *s, spot k, int i) {
    if (!s->dots[0].life) sit(&s->dots[0], k);
    s->n[0] = k->x;
    s->n[1] = k->y;
    s->n[2] += 17;
}
static void trail_step(light_state *s) {
    light_dot *d  = &s->dots[0];
    int        dx = s->n[0] - WHOLE(d->x), dy = s->n[1] - WHOLE(d->y), far = most(light_far(dx, dy), 11), i;
    light_fade(s->cells, 2);
    if (!d->life) return;
    d->x += dx * 352 / far;
    d->y += dy * 352 / far;
    i           = light_nearest(s, WHOLE(d->x), WHOLE(d->y));
    s->cells[i] = 255;
    s->tints[i] = s->n[2];
}
static ink trail(light_state *s, spot k, int i) {
    int v = s->cells[i];
    return light_hsv(s->look.hue + s->tints[i], v > 240 ? s->look.sat / 2 : s->look.sat, most(scale(v, v), 4));
}
const light_mode light_trail = {trail, trail_step, trail_press, 12};

/* A pressed key catches fire, the fire spreads over the grass and leaves ashes that grow green again.
 * cells: the fire, tints: the ashes. */
static void wildfire_press(light_state *s, spot k, int i) {
    s->cells[i] = 255;
    s->tints[i] = 0;
}
static void wildfire_step(light_state *s) {
    int keys = s->board->keys;
    light_fade(s->tints, 3);
    for (int i = 0; i < keys; i++) {
        spot k = &s->board->spots[i];
        int  j = light_pick(s, keys);
        if (!s->cells[i]) continue;
        s->cells[i] = less(s->cells[i], 8);
        if (!s->cells[i]) s->tints[i] = 255;
        if (s->cells[i] > 210 || s->cells[j] || s->tints[j]) continue;
        if (light_near(&s->board->spots[j], k->x, k->y, 1) > 231) s->cells[j] = 255;
    }
}
static ink wildfire(light_state *s, spot k, int i) {
    int fire = s->cells[i], ash = s->tints[i];
    if (fire) return light_glow(scale(most(fire, 70), 150 + scale(light_noise(s->t * 2, i * 300), 102)), s->look.hue);
    if (ash > 200) return light_glow((ash - 200) * 3 / 2, s->look.hue);
    return light_hsv(88, 245, (200 - ash) / 7 + 3);
}
const light_mode light_wildfire = {wildfire, wildfire_step, wildfire_press, 50};

/* Ice grows over the keys from the edges, and pressing melts it. cells: how thick it is. */
static void frost_press(light_state *s, spot k, int i) {
    for (int j = 0; j < s->board->keys; j++) {
        int near = light_near(&s->board->spots[j], k->x, k->y, 5);
        if (near) s->cells[j] = near > 130 ? 0 : s->cells[j] / 3;
    }
}
static void frost_step(light_state *s) {
    int keys = s->board->keys;
    for (int i = 0; i < keys; i++) {
        spot k = &s->board->spots[i], other;
        int  j = light_pick(s, keys), ice = s->cells[i];
        other  = &s->board->spots[j];
        if (ice) {
            if (ice < 150 + light_hash(i, 8) * 2 / 5) ice += 3;
        } else if (s->cells[j] > 90) {
            ice = light_near(k, other->x, other->y, 1) > 232;
        } else if (k->from == 0 || k->to == s->board->cols - 1) {
            ice = light_random(s) < 3;
        }
        s->cells[i] = ice;
    }
}
static ink frost(light_state *s, spot k, int i) {
    int ice = s->cells[i];
    ink c   = light_mix(light_hsv(168, 245, 26), light_hsv(142, 95, 215), ice);
    if (light_noise(s->t / 5, i * 333) > 205) c = light_add(c, 0, 0, ice / 3);
    return light_add(c, 18, 245, s->touch[i]);
}
const light_mode light_frost = {frost, frost_step, frost_press, 50};

/* Every pressed key takes the next colour and keeps it. cells: painted, tints: colours. n: the next one. */
static void palette_press(light_state *s, spot k, int i) {
    s->cells[i] = 1;
    s->tints[i] = s->n[0] += 19;
}
static ink palette(light_state *s, spot k, int i) {
    int touch = s->touch[i];
    if (!s->cells[i]) return light_hsv(s->look.hue, s->look.sat / 3, 7);
    return light_hsv(s->look.hue + s->tints[i], less(s->look.sat, touch / 2), 180 + touch / 4);
}
const light_mode light_palette = {palette, 0, palette_press, 0};

/* Where a light goes that follows the keys: to the last one for a few seconds, then it strolls about. */
static void lure(const light_state *s, int *x, int *y) {
    *x = 112 + light_swing(s->t / 37, 96);
    *y = 32 + light_swing(s->t / 23, 25);
    if (s->key == LIGHT_NO_KEY || s->now - s->pressed > 3500) return;
    *x = s->board->spots[s->key].x;
    *y = s->board->spots[s->key].y;
}

/* A swarm gathers round the last key and flies about when nobody types. */
static void swarm_step(light_state *s) {
    int x, y;
    lure(s, &x, &y);
    for (int n = 0; n < LIGHT_DOTS; n++) {
        light_dot *d = &s->dots[n];
        if (s->fresh) d->x = FINE(n * 17);
        d->vx += light_limit(x - WHOLE(d->x), 36) / 5 + light_pick(s, 15) - 7;
        d->vy += light_limit(y - WHOLE(d->y), 24) / 5 + light_pick(s, 11) - 5;
        d->vx -= d->vx / 14;
        d->vy -= d->vy / 9;
        light_fly(d);
    }
}
static ink swarm(light_state *s, spot k, int i) {
    int v = 0;
    for (int n = 0; n < LIGHT_DOTS; n++) v += light_near_dot(k, &s->dots[n], 16) / 2;
    v = least(v, 255);
    return light_hsv(s->look.hue - v / 16, less(s->look.sat, v / 3), most(v, 5));
}
const light_mode light_swarm = {swarm, swarm_step, 0, 20};

/* A key strikes a string: the note rises along its column over a row of black and white keys. */
static void piano_press(light_state *s, spot k, int i) {
    light_dot *d = another(s);
    d->x         = k->x;
    d->y         = FINE(70);
    d->hue       = k->x * 7 / 8;
    d->life      = 255;
}
static void piano_step(light_state *s) {
    for (int n = 0; n < LIGHT_DOTS; n++) {
        s->dots[n].y -= 46;
        s->dots[n].life = less(s->dots[n].life, 4);
    }
}
static ink piano(light_state *s, spot k, int i) {
    int low = s->board->rows - 1 - k->row, tone = k->from % 7;
    ink c   = light_hsv(30, 40, low == 0 || (low == 1 && (tone == 2 || tone == 6)) ? 46 : 3);
    for (int n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d    = &s->dots[n];
        int              down = k->y - WHOLE(d->y);
        if (down < -8 || bare(k->x - d->x) > 7 + k->half) continue;
        c = light_add(c, d->hue, 235, scale(down < 8 ? 255 : less(255, down * 5), d->life));
    }
    return c;
}
const light_mode light_piano = {piano, piano_step, piano_press, 20};

/* A pressed key breaks and its pieces fly apart. */
static void shards_press(light_state *s, spot k, int i) {
    int turn = light_random(s);
    for (int n = 0; n < 7; n++) {
        light_dot *d = another(s);
        sit(d, k);
        d->vx  = light_swing(turn + 64, 96);
        d->vy  = light_swing(turn, 64);
        d->hue = light_pick(s, 44);
        turn += 36;
    }
}
static void shards_step(light_state *s) {
    for (int n = 0; n < LIGHT_DOTS; n++) {
        light_dot *d = &s->dots[n];
        light_fly(d);
        d->vx -= d->vx / 16;
        d->vy += 1;
        d->life = less(d->life, 6);
    }
}
static ink shards(light_state *s, spot k, int i) {
    ink c = s->touch[i] > 200 ? light_hsv(s->look.hue, 30, 255) : light_chosen(s, 0, 5);
    for (int n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d = &s->dots[n];
        c                  = light_sum(c, light_chosen(s, d->hue, scale(light_near_dot(k, d, 17), d->life)));
    }
    return c;
}
const light_mode light_shards = {shards, shards_step, shards_press, 20};

/* The faster one types, the further the scale lights up. n: the needle and the mark of the best speed. */
static void speedo_step(light_state *s) {
    s->n[0] += light_limit(s->busy * 4 - s->n[0], 12);
    s->n[1] = most(s->n[0], s->n[1] - 1);
}
static ink speedo(light_state *s, spot k, int i) {
    int needle = s->n[0] / 4, best = s->n[1] / 4, hue = 92 - k->x * 2 / 5;
    if (bare(k->x - best) < 8 + k->half && best > 8) return light_hsv(hue, 70, 220);
    return light_hsv(hue, 250, k->x - k->half < needle ? 150 + light_near(k, needle, k->y, 5) * 2 / 5 : 12);
}
const light_mode light_speedo = {speedo, speedo_step, 0, 20};

/* Every key comes back three times, wider and weaker. dots: hue is the key, x the time. */
static void echo_press(light_state *s, spot k, int i) {
    light_dot *d = another(s);
    d->hue       = i;
    d->x         = s->now / 16;
    d->life      = 1;
}
static ink echo(light_state *s, spot k, int i) {
    ink c = light_chosen(s, 0, 4);
    for (int n = 0; n < LIGHT_DOTS; n++) {
        const light_dot *d    = &s->dots[n];
        int              past = s->now / 16 - d->x, turn = past / 38;
        spot             from = &s->board->spots[d->hue];
        past %= 38;
        if (!d->life || turn > 3 || past > 25) continue;
        past = scale(light_near(k, from->x, from->y, 24 - turn * 6), 255 - past * 10);
        c    = light_sum(c, light_chosen(s, turn * 26, scale(past, 255 - turn * 62)));
    }
    return c;
}
const light_mode light_echo = {echo, 0, echo_press, 0};

/* A beam follows the keys and uncovers a bright picture under the dark. n: its place. */
static void spotlight_step(light_state *s) {
    int x, y;
    lure(s, &x, &y);
    s->n[0] += (FINE(x) - s->n[0]) / 9;
    s->n[1] += (FINE(y) - s->n[1]) / 9;
}
static ink spotlight(light_state *s, spot k, int i) {
    int far = light_far(k->x - WHOLE(s->n[0]), k->y - WHOLE(s->n[1]));
    return light_hsv(k->x * 3 / 2 + k->y * 2 + s->t / 45, far < 12 ? 150 : 235, most(light_clamp(640 - far * 17), 3));
}
const light_mode light_spotlight = {spotlight, spotlight_step, 0, 16};

/* The hands fight for the keyboard: every key pushes the border away from its hand.
 * n: the border, ticks of the victory, the winner. */
static void duel_press(light_state *s, spot k, int i) {
    if (!s->n[1]) s->n[0] += k->x < 112 ? 9 : -9;
}
static void duel_step(light_state *s) {
    if (s->fresh) s->n[0] += 112;
    if (s->n[1]) {
        if (!--s->n[1]) s->n[0] = 112;
        return;
    }
    s->n[0] += light_limit(112 - s->n[0], 1);
    if (bare(s->n[0] - 112) < 98) return;
    s->n[1] = 26;
    s->n[2] = s->n[0] > 112;
}
static ink duel(light_state *s, spot k, int i) {
    int off = k->x - s->n[0], turn = (s->n[1] ? s->n[2] : off < 0) ? 0 : 128;
    if (s->n[1]) return light_chosen(s, turn, bump(s->n[1] * 32));
    if (bare(off) < 8 + k->half) return light_hsv(40, 40, 160 + light_noise(s->t * 2, k->y * 40) / 3);
    return light_add(light_chosen(s, turn, 70 + less(110, bare(off))), s->look.hue + turn, 60, s->touch[i]);
}
const light_mode light_duel = {duel, duel_step, duel_press, 60};

/* A key lights up: press it before it turns red. The top row counts the hits.
 * n: the wanted key, hits in a row, time left, whether the last key was right. */
static void trainer_next(light_state *s) {
    int old = s->n[0];
    while (s->n[0] == old) s->n[0] = light_pick(s, s->board->keys);
    s->n[2] = 255;
}
static void trainer_press(light_state *s, spot k, int i) {
    s->n[3] = i == s->n[0];
    s->n[1] = s->n[3] ? s->n[1] + 1 : 0;
    if (s->n[3]) trainer_next(s);
}
static void trainer_step(light_state *s) {
    if (--s->n[2] > 0) return;
    s->n[1] = 0;
    trainer_next(s);
}
static ink trainer(light_state *s, spot k, int i) {
    if (i == s->n[0]) return light_hsv(s->n[2] / 3, 250, 170 + light_wave(s->t / 3) / 3);
    return light_add(light_chosen(s, 0, k->row == 0 && k->from < s->n[1] ? 90 : 6), s->n[3] ? 90 : 0, 255, s->touch[i]);
}
const light_mode light_trainer = {trainer, trainer_step, trainer_press, 20};

/* A key knocks its neighbours over: both ways along the rows the keys fall one after another and turn
 * another colour. dots, the newest first: x is where a wave began, y how far it has come. n: the next hue. */
static int domino_place(spot k) { return k->row * 224 + (k->row & 1 ? 224 - k->x : k->x); }
static void domino_press(light_state *s, spot k, int i) {
    light_dot *d = s->dots;
    for (int n = 7; n; n--) d[n] = d[n - 1];
    d->x    = domino_place(k);
    d->y    = 0;
    d->hue  = s->n[0] += 40;
    d->life = 1;
}
static void domino_step(light_state *s) {
    for (int n = 0; n < 8; n++) s->dots[n].y += 8;
}
static ink domino(light_state *s, spot k, int i) {
    for (int n = 0; n < 8; n++) {
        const light_dot *d    = &s->dots[n];
        int              past = d->y - bare(domino_place(k) - d->x);
        if (!d->life || past < 0) continue;
        if (past < 26) return light_hsv(s->look.hue + d->hue, s->look.sat / 5, 255);
        return light_chosen(s, d->hue, 130);
    }
    return light_chosen(s, 0, 130);
}
const light_mode light_domino = {domino, domino_step, domino_press, 16};
