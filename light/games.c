/* Games that play themselves.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Conway's Life on a field without edges. A pressed key wakes the cells around it.
 * cells: bit 0 lives now, bit 1 will live. tints: how bright a cell is. n: generations, dull ones, ticks. */
static void life_seed(light_state *s) {
    for (uint8_t i = 0; i < LIGHT_CELLS; i++) s->cells[i] = light_random(s) < 95;
    s->n[0] = s->n[1] = 0;
}
static void life_next(light_state *s) {
    uint8_t rows = s->board->rows, cols = s->board->cols, alive = 0, changed = 0;
    for (uint8_t r = 0; r < rows; r++) {
        for (uint8_t c = 0; c < cols; c++) {
            uint8_t near = 0, *cell = &s->cells[CELL(r, c)];
            for (uint8_t n = 0; n < 9; n++) {
                if (n != 4) near += s->cells[CELL((r + rows - 1 + n / 3) % rows, (c + cols - 1 + n % 3) % cols)] & 1;
            }
            if (near == 3 || (near == 2 && (*cell & 1))) *cell |= 2;
        }
    }
    for (uint8_t i = 0; i < LIGHT_CELLS; i++) {
        changed += (s->cells[i] & 1) != s->cells[i] >> 1;
        s->cells[i] >>= 1;
        alive += s->cells[i];
    }
    s->n[1] = changed < 3 ? s->n[1] + 1 : 0;
    if (!alive || s->n[1] > 3 || ++s->n[0] > 70) life_seed(s);
}
static void life_step(light_state *s) {
    if (s->fresh) life_seed(s);
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t i = 0; i < LIGHT_CELLS; i++) {
            s->tints[i] = s->cells[i] & 1 ? plus(s->tints[i], 26) : less(s->tints[i], 11);
        }
        if (++s->n[2] < 20) continue;
        s->n[2] = 0;
        life_next(s);
    }
}
static void life_press(light_state *s, spot k, uint8_t i) {
    uint8_t up = k->row ? k->row - 1 : k->row + 1;
    s->cells[CELL(k->row, k->from)] |= 1;
    s->cells[CELL(up, k->from)] |= 1;
    s->cells[CELL(k->row, k->from ? k->from - 1 : 1)] |= 1;
    s->n[1] = 0;
}
static light_rgb life(light_state *s, spot k, uint8_t i) {
    uint8_t v = light_cell(s->tints, k);
    return light_hsv((uint8_t)(s->look.hue + (255 - v) / 4), s->look.sat, most(v, 5));
}
const light_mode light_life = {life, life_step, life_press};

/* A snake looks for food and grows until it bites itself.
 * cells: for how many moves the body stays. n: row and column of the head, length, row and column of the food,
 * ticks until it starts again. */
static const int8_t across[4] = {1, 0, -1, 0}, down[4] = {0, 1, 0, -1};
static bool snake_free(const light_state *s, int8_t row, int8_t col) {
    return row >= 0 && col >= 0 && row < s->board->rows && col < s->board->cols && s->cells[CELL(row, col)] < 2;
}
static void snake_food(light_state *s) {
    for (uint8_t tries = 0; tries < 30; tries++) {
        spot k  = &s->board->spots[light_pick(s, s->board->keys)];
        s->n[3] = k->row;
        s->n[4] = (k->from + k->to) / 2;
        if (!s->cells[CELL(s->n[3], s->n[4])]) return;
    }
}
static void snake_move(light_state *s) {
    uint8_t closest = 255, best = 4;
    for (uint8_t turn = 0; turn < 4; turn++) {
        int8_t  row = s->n[0] + down[turn], col = s->n[1] + across[turn];
        uint8_t far, exits = 0;
        if (!snake_free(s, row, col)) continue;
        for (uint8_t next = 0; next < 4; next++) exits += snake_free(s, row + down[next], col + across[next]);
        far = bare(row - s->n[3]) + bare(col - s->n[4]) + (exits ? 0 : 100);
        if (far < closest) {
            closest = far;
            best    = turn;
        }
    }
    if (best == 4) {
        s->n[5] = 10;
        return;
    }
    for (uint8_t i = 0; i < LIGHT_CELLS; i++) s->cells[i] = less(s->cells[i], 1);
    s->n[0] += down[best];
    s->n[1] += across[best];
    if (s->n[0] == s->n[3] && s->n[1] == s->n[4]) {
        s->n[2]++;
        for (uint8_t i = 0; i < LIGHT_CELLS; i++) s->cells[i] += s->cells[i] > 0;
        s->cells[CELL(s->n[0], s->n[1])] = s->n[2];
        snake_food(s);
    }
    s->cells[CELL(s->n[0], s->n[1])] = s->n[2];
}
static void snake_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 170); ticks; ticks--) {
        if (!s->n[2] || s->n[5]) {
            if (s->n[5] && --s->n[5]) continue;
            for (uint8_t i = 0; i < LIGHT_CELLS; i++) s->cells[i] = 0;
            s->n[0] = light_pick(s, s->board->rows);
            s->n[1] = light_pick(s, s->board->cols);
            s->n[2] = 4;
            snake_food(s);
        }
        snake_move(s);
    }
}
static light_rgb snake(light_state *s, spot k, uint8_t i) {
    uint8_t stays = light_cell(s->cells, k);
    if (stays && (s->n[5] & 1)) return light_hsv(0, 255, 255);
    if (stays && stays == s->n[2]) return light_hsv(s->look.hue, s->look.sat / 4, 255);
    if (stays) return light_hsv((uint8_t)(s->look.hue + (s->n[2] - stays) * 4), s->look.sat, 60 + stays * 150 / s->n[2]);
    if (k->row == s->n[3] && k->from <= s->n[4] && k->to >= s->n[4]) return light_hsv(0, 255, 130 + light_wave((uint8_t)(s->t / 3)) / 2);
    return light_hsv(s->look.hue, s->look.sat, 4);
}
const light_mode light_snake = {snake, snake_step, 0};

/* Two rackets and a ball that gets faster until somebody misses.
 * n: the rackets, ticks after a miss, the side that missed. */
static void pong_serve(light_state *s) {
    s->dots[0].x  = FINE(112);
    s->dots[0].y  = FINE(10 + light_pick(s, 44));
    s->dots[0].vx = light_random(s) & 1 ? 52 : -52;
    s->dots[0].vy = light_pick(s, 41) - 20;
}
static void pong_step(light_state *s) {
    light_dot *d = &s->dots[0];
    if (s->fresh) {
        s->n[0] = s->n[1] = 32;
        pong_serve(s);
    }
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        uint8_t side = d->vx > 0;
        int16_t off;
        if (s->n[2]) {
            if (!--s->n[2]) pong_serve(s);
            continue;
        }
        d->x += d->vx;
        d->y += d->vy;
        if (d->y < 0 || d->y > FINE(64)) {
            d->vy = -d->vy;
            d->y += d->vy;
        }
        s->n[side] += limit(WHOLE(d->y) - s->n[side], 1);
        s->n[!side] += limit(32 - s->n[!side], ticks & 1);
        if (side ? d->x < FINE(212) : d->x > FINE(12)) continue;
        off = WHOLE(d->y) - s->n[side];
        if (bare(off) < 16) {
            d->vx = side ? -d->vx - 5 : 5 - d->vx;
            d->vy = limit(d->vy + off * 2, 42);
        } else {
            s->n[2] = 45;
            s->n[3] = side;
        }
    }
}
static light_rgb pong(light_state *s, spot k, uint8_t i) {
    uint8_t side = k->x > 112;
    uint8_t hue  = s->look.hue + (side ? 128 : 0);
    if (s->n[2] && s->n[3] == side) return light_hsv(0, 255, scale((uint8_t)(s->n[2] * 4), 150));
    if ((k->from == 0 || k->to == s->board->cols - 1) && bare(k->y - s->n[side]) < 15) return light_hsv(hue, s->look.sat, 255);
    if (s->n[2]) return light_hsv(hue, s->look.sat, 5);
    return light_sum(light_hsv(hue, s->look.sat, 5), light_hsv(40, 20, light_near_dot(k, &s->dots[0], 16)));
}
const light_mode light_pong = {pong, pong_step, 0};

/* Blocks fall to the left. Every nibble of a shape is a row, every bit of it a column. */
static const uint16_t shapes[19] = {0x000F, 0x1111, 0x0033, 0x0027, 0x0072, 0x0131, 0x0232, 0x0036, 0x0231, 0x0063,
                                    0x0132, 0x0074, 0x0017, 0x0223, 0x0311, 0x0071, 0x0047, 0x0113, 0x0322};
static const uint8_t  kinds[8]   = {0, 2, 3, 7, 9, 11, 15, 19}, paints[7] = {128, 40, 205, 85, 0, 18, 165};

static bool block_part(uint8_t shape, int8_t row, int8_t col) {
    return row >= 0 && col >= 0 && row < 4 && col < 4 && (shapes[shape] >> (row * 4 + col) & 1);
}
static bool block_fits(const light_state *s, uint8_t shape, int8_t row, int8_t col) {
    for (uint8_t n = 0; n < 16; n++) {
        int8_t r = row + n / 4, c = col + n % 4;
        if (!(shapes[shape] >> n & 1)) continue;
        if (c < 0 || r >= s->board->rows || (c < s->board->cols && s->cells[CELL(r, c)])) return false;
    }
    return true;
}
/* n: the shape, its row and column, the row it wants, its colour, ticks of the flash.
 * cells: the colours of what has fallen, 0 is empty. tints: 1 for full columns. */
static void block_next(light_state *s) {
    uint8_t kind = light_pick(s, 7), best = 255;
    for (uint8_t shape = kinds[kind]; shape < kinds[kind + 1]; shape++) {
        for (uint8_t row = 0; row < s->board->rows; row++) {
            int8_t  col = s->board->cols;
            uint8_t bad = 0;
            if (!block_fits(s, shape, row, col)) continue;
            while (block_fits(s, shape, row, col - 1)) col--;
            for (uint8_t n = 0; n < 16; n++) {
                int8_t r = row + n / 4, c = col + n % 4;
                if (!(shapes[shape] >> n & 1)) continue;
                bad += c;
                if (c > 0 && c <= s->board->cols && !s->cells[CELL(r, c - 1)] && !block_part(shape, n / 4, n % 4 - 1)) bad += 9;
            }
            if (bad >= best) continue;
            best    = bad;
            s->n[0] = shape;
            s->n[3] = row;
        }
    }
    s->n[1] = shapes[s->n[0]] > 0xFFF ? s->n[3] : light_pick(s, s->board->rows - 2);
    s->n[2] = s->board->cols;
    s->n[4] = paints[kind] | 1;
    if (!block_fits(s, s->n[0], s->n[1], s->n[2])) s->n[1] = s->n[3];
}
static void block_land(light_state *s) {
    uint8_t rows = s->board->rows, cols = s->board->cols;
    for (uint8_t n = 0; n < 16; n++) {
        uint8_t c = s->n[2] + n % 4;
        if ((shapes[s->n[0]] >> n & 1) && c < cols) s->cells[CELL(s->n[1] + n / 4, c)] = s->n[4];
    }
    for (uint8_t c = 0; c < cols; c++) {
        uint8_t full = 1;
        for (uint8_t r = 0; r < rows; r++) full &= s->cells[CELL(r, c)] > 0;
        s->tints[c] = full;
        if (full) s->n[5] = 4;
    }
}
static void block_clear(light_state *s) {
    uint8_t rows = s->board->rows, cols = s->board->cols, to = 0;
    for (uint8_t c = 0; c < cols; c++) {
        if (s->tints[c]) continue;
        for (uint8_t r = 0; r < rows; r++) s->cells[CELL(r, to)] = s->cells[CELL(r, c)];
        to++;
    }
    for (; to < cols; to++) {
        for (uint8_t r = 0; r < rows; r++) s->cells[CELL(r, to)] = 0;
    }
    for (uint8_t c = 0; c < cols; c++) s->tints[c] = 0;
}
static void blocks_step(light_state *s) {
    if (s->fresh) block_next(s);
    for (uint8_t ticks = light_due(s, 110); ticks; ticks--) {
        int8_t side = limit(s->n[3] - s->n[1], 1);
        if (s->n[5]) {
            if (--s->n[5]) continue;
            block_clear(s);
            block_next(s);
            continue;
        }
        if (side && block_fits(s, s->n[0], s->n[1] + side, s->n[2])) s->n[1] += side;
        if (block_fits(s, s->n[0], s->n[1], s->n[2] - 1)) {
            s->n[2]--;
            continue;
        }
        block_land(s);
        for (uint8_t r = 0; r < s->board->rows; r++) {
            if (!s->cells[CELL(r, s->board->cols - 3)]) continue;
            for (uint8_t c = 0; c < s->board->cols; c++) s->tints[c] = 1;
            s->n[5] = 8;
        }
        if (!s->n[5]) block_next(s);
    }
}
static light_rgb blocks(light_state *s, spot k, uint8_t i) {
    for (uint8_t c = k->from; c <= k->to; c++) {
        if (s->n[5] && s->tints[c]) return light_hsv(40, 20, s->n[5] & 1 ? 255 : 60);
        if (!s->n[5] && block_part(s->n[0], k->row - s->n[1], c - s->n[2])) return light_hsv(s->n[4], 235, 255);
    }
    for (uint8_t c = k->from; c <= k->to; c++) {
        if (s->cells[CELL(k->row, c)]) return light_hsv(s->cells[CELL(k->row, c)], 245, 170);
    }
    return light_hsv(170, 200, 5);
}
const light_mode light_blocks = {blocks, blocks_step, 0};

/* A round yellow fellow eats dots along the rows with ghosts behind, then turns round and hunts them. */
static light_rgb chase(light_state *s, spot k, uint8_t i) {
    static const uint8_t ghosts[3] = {0, 228, 20};
    uint8_t              cols      = s->board->cols, all = s->board->rows * cols;
    uint16_t             beat      = s->t / 110 % (2 * (all + 14));
    bool                 back      = beat >= all + 14;
    int16_t              hero      = back ? 2 * all + 27 - beat : beat;
    int16_t              low       = k->row * cols + (k->row & 1 ? cols - 1 - k->to : k->from);
    int16_t              high      = low + k->to - k->from;
    if (hero >= low && hero <= high) return light_hsv(38, 240, s->t / 110 & 1 ? 255 : 170);
    for (uint8_t n = 0; n < 3; n++) {
        int16_t ghost = back ? hero - 4 - n * 3 + (all + 14 - hero) / 8 : hero - 5 - n * 2;
        if (ghost < low || ghost > high || (back && ghost >= hero)) continue;
        return light_hsv(back ? 170 : ghosts[n], 245, back && (s->t / 220 & 1) ? 90 : 235);
    }
    if (!back && low > hero) return light_hsv(28, 90, low & 1 ? 6 : 42);
    return light_hsv(165, 240, 7);
}
const light_mode light_chase = {chase, 0, 0};

/* A car on a night road steers clear of the others. n: its height in 1/16. dots: the others. */
static void highway_step(light_state *s) {
    uint8_t last = s->board->rows - 1;
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        int16_t best = s->n[1], room[8];
        if (s->fresh && !s->n[2]) best = s->n[1] = s->n[2] = 2;
        for (uint8_t lane = 0; lane <= last; lane++) room[lane] = 300;
        for (uint8_t n = 0; n < 5; n++) {
            light_dot *d = &s->dots[n];
            if (d->x < -FINE(20) || !d->vx) {
                d->x    = FINE(240 + light_pick(s, 200));
                d->life = light_pick(s, last + 1);
                d->vx   = -26 - light_pick(s, 30);
                d->y    = FINE(d->life * 64 / last);
            }
            d->x += d->vx;
            if (d->x > FINE(20) && WHOLE(d->x) < room[d->life]) room[d->life] = WHOLE(d->x);
        }
        if (s->n[1] && room[s->n[1] - 1] > room[best] + 30) best = s->n[1] - 1;
        if (s->n[1] < last && room[s->n[1] + 1] > room[best] + 30) best = s->n[1] + 1;
        if (room[s->n[1]] < 120 && bare(s->n[0] - s->n[1] * 1024 / last) < 60) s->n[1] = best;
        s->n[0] += limit(s->n[1] * 1024 / last - s->n[0], 28);
    }
}
static light_rgb highway(light_state *s, spot k, uint8_t i) {
    int16_t   y    = s->n[0] / 16;
    uint8_t   mark = (uint8_t)(k->x + s->t / 5) % 64 < 16 ? 26 : 5;
    light_rgb c    = light_hsv(30, 60, k->row & 1 ? mark : 5);
    if (k->x > 44) c = light_sum(c, light_hsv(38, 90, scale(light_near(k, k->x, y, 14), clamp(150 - (k->x - 44) * 2))));
    for (uint8_t n = 0; n < 5; n++) c = light_mix(c, light_hsv(0, 255, 255), light_near_dot(k, &s->dots[n], 14));
    return light_mix(c, light_hsv(s->look.hue, s->look.sat, 255), light_near(k, 38, y, 12));
}
const light_mode light_highway = {highway, highway_step, 0};

/* Balls bounce until they are tired, then get a kick. A pressed key kicks those around it. */
static void balls_step(light_state *s) {
    for (uint8_t ticks = light_due(s, 20); ticks; ticks--) {
        for (uint8_t n = 0; n < 5; n++) {
            light_dot *d = &s->dots[n];
            if (!d->life) {
                d->x    = FINE(20 + n * 46);
                d->y    = FINE(light_pick(s, 40));
                d->vx   = light_pick(s, 60) - 30;
                d->hue  = n * 51;
                d->life = 1;
            }
            d->vy += 3;
            d->x += d->vx;
            d->y += d->vy;
            if (d->y > FINE(62)) {
                d->y  = FINE(62);
                d->vy = d->vy > 44 ? -d->vy * 7 / 8 : -84 - light_pick(s, 36);
            }
            if (d->x < 0 || d->x > FINE(224)) d->vx = d->x < 0 ? bare(d->vx) : -bare(d->vx);
        }
    }
}
static void balls_press(light_state *s, spot k, uint8_t i) {
    for (uint8_t n = 0; n < 5; n++) {
        light_dot *d = &s->dots[n];
        if (light_near_dot(k, d, 5) < 20) continue;
        d->vx = limit(d->vx + (WHOLE(d->x) < k->x ? -24 : 24), 60);
        d->vy = -105;
    }
}
static light_rgb balls(light_state *s, spot k, uint8_t i) {
    light_rgb c = {3, 3, 4};
    for (uint8_t n = 0; n < 5; n++) c = light_sum(c, light_hsv(s->dots[n].hue, 245, light_near_dot(k, &s->dots[n], 12)));
    return c;
}
const light_mode light_balls = {balls, balls_step, balls_press};
