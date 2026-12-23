/* Games that play themselves.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* Conway's Life on a field without edges. A pressed key wakes the cells around it.
 * cells: bit 0 lives now, bit 1 will live. tints: how bright a cell is. n: generations, dull ones, ticks. */
static void life_step(light_state *s) {
    int rows = s->board->rows, cols = s->board->cols, alive = 0, changed = 0;
    for (int i = 0; i < LIGHT_CELLS; i++) s->tints[i] = s->cells[i] & 1 ? light_plus(s->tints[i], 26) : less(s->tints[i], 11);
    if (s->fresh) s->n[2] = 19;
    if (++s->n[2] < 20) return;
    s->n[2] = 0;
    for (int r = 0; r < rows; r++) {
        for (int c = 0; c < cols; c++) {
            int      near = 0;
            uint8_t *cell = &s->cells[CELL(r, c)];
            for (int n = 0; n < 9; n++) near += s->cells[CELL((r + rows - 1 + n / 3) % rows, (c + cols - 1 + n % 3) % cols)] & 1;
            /* the cell itself is among them */
            if (near == 3 || (near == 4 && (*cell & 1))) *cell |= 2;
        }
    }
    for (int i = 0; i < LIGHT_CELLS; i++) {
        int cell = s->cells[i];
        changed += (cell ^ (cell >> 1)) & 1;
        s->cells[i] = cell >>= 1;
        alive += cell;
    }
    s->n[1] = changed < 3 ? s->n[1] + 1 : 0;
    if (alive && s->n[1] < 4 && ++s->n[0] < 71) return;
    for (int i = 0; i < LIGHT_CELLS; i++) s->cells[i] = light_random(s) < 95;
    s->n[0] = s->n[1] = 0;
}
static void life_press(light_state *s, spot k, int i) {
    uint8_t *cell = &s->cells[CELL(k->row, k->from)];
    cell[0] |= 1;
    cell[k->row ? -16 : 16] |= 1;
    cell[k->from ? -1 : 1] |= 1;
    s->n[1] = 0;
}
static ink life(light_state *s, spot k, int i) {
    int v = light_cell(s->tints, k);
    return light_chosen(s, (255 - v) / 4, most(v, 5));
}
const light_mode light_life = {life, life_step, life_press, 20};

/* A snake looks for food and grows until it bites itself.
 * cells: for how many moves the body stays. n: row and column of the head, length, row and column of the food,
 * ticks until it starts again. */
static bool snake_free(const light_state *s, int row, int col) {
    return row >= 0 && col >= 0 && row < s->board->rows && col < s->board->cols && s->cells[CELL(row, col)] < 2;
}
static void snake_food(light_state *s) {
    for (int tries = 0; tries < 30; tries++) {
        spot k  = &s->board->spots[light_pick(s, s->board->keys)];
        s->n[3] = k->row;
        s->n[4] = middle(k);
        if (!s->cells[CELL(s->n[3], s->n[4])]) return;
    }
}
static void snake_step(light_state *s) {
    static const int8_t ways[5] = {0, 1, 0, -1, 0};
    int                 closest = 999, best = 0;
    if (!s->n[2] || s->n[5]) {
        if (s->n[5] && --s->n[5]) return;
        light_fade(s->cells, 255);
        s->n[0] = light_pick(s, s->board->rows);
        s->n[1] = light_pick(s, s->board->cols);
        s->n[2] = 4;
        snake_food(s);
    }
    for (int turn = 0; turn < 4; turn++) {
        int row = s->n[0] + ways[turn], col = s->n[1] + ways[turn + 1], far = 100;
        if (!snake_free(s, row, col)) continue;
        for (int next = 0; next < 4; next++) {
            if (snake_free(s, row + ways[next], col + ways[next + 1])) far = 0;
        }
        far += bare(row - s->n[3]) + bare(col - s->n[4]);
        if (far < closest) {
            closest = far;
            best    = turn;
        }
    }
    if (closest == 999) {
        s->n[5] = 10;
        return;
    }
    light_fade(s->cells, 1);
    s->n[0] += ways[best];
    s->n[1] += ways[best + 1];
    s->cells[CELL(s->n[0], s->n[1])] = s->n[2];
    if (s->n[0] == s->n[3] && s->n[1] == s->n[4]) {
        s->n[2]++;
        for (int i = 0; i < LIGHT_CELLS; i++) s->cells[i] += s->cells[i] > 0;
        snake_food(s);
    }
}
static ink snake(light_state *s, spot k, int i) {
    int stays = light_cell(s->cells, k);
    if (stays) {
        if (s->n[5] & 1) return light_hsv(0, 255, 255);
        if (stays == s->n[2]) return light_hsv(s->look.hue, s->look.sat / 4, 255);
        return light_chosen(s, (s->n[2] - stays) * 4, 60 + stays * 150 / s->n[2]);
    }
    if (k->row == s->n[3] && k->from <= s->n[4] && k->to >= s->n[4]) return light_hsv(0, 255, 130 + light_wave(s->t / 3) / 2);
    return light_chosen(s, 0, 4);
}
const light_mode light_snake = {snake, snake_step, 0, 170};

/* Two rackets and a ball that gets faster until somebody misses.
 * n: the rackets, ticks until the ball comes, the side that missed. */
static void pong_step(light_state *s) {
    light_dot *d    = &s->dots[0];
    int        side = d->vx > 0, off;
    if (s->fresh) {
        s->n[0] = s->n[1] = 32;
        s->n[2] = 1;
    }
    if (s->n[2]) {
        if (--s->n[2]) return;
        d->x  = FINE(112);
        d->y  = FINE(10 + light_pick(s, 44));
        d->vx = light_random(s) & 1 ? 52 : -52;
        d->vy = light_pick(s, 41) - 20;
        return;
    }
    light_fly(d);
    if (d->y < 0 || d->y > FINE(64)) {
        d->vy = -d->vy;
        d->y += d->vy;
    }
    off = WHOLE(d->y) - s->n[side];
    s->n[side] += light_limit(off, 1);
    s->n[!side] += light_limit(32 - s->n[!side], 1);
    if (bare(d->x - FINE(112)) < FINE(100)) return;
    if (bare(off) < 16) {
        d->vx = side ? -d->vx - 5 : 5 - d->vx;
        d->vy = light_limit(d->vy + off * 2, 42);
    } else {
        s->n[2] = 45;
        s->n[3] = side;
    }
}
static ink pong(light_state *s, spot k, int i) {
    int side = k->x > 112, turn = side * 128;
    if (s->n[2] && s->n[3] == side) return light_hsv(0, 255, s->n[2] * 5 / 2);
    if ((k->from == 0 || k->to == s->board->cols - 1) && bare(k->y - s->n[side]) < 15) return light_chosen(s, turn, 255);
    return light_add(light_chosen(s, turn, 5), 40, 20, s->n[2] ? 0 : light_near_dot(k, &s->dots[0], 16));
}
const light_mode light_pong = {pong, pong_step, 0, 20};

/* Blocks fall to the left. Every nibble of a shape is a row, every bit of it a column. */
static const uint16_t shapes[19] = {0x000F, 0x1111, 0x0033, 0x0027, 0x0072, 0x0131, 0x0232, 0x0036, 0x0231, 0x0063,
                                    0x0132, 0x0074, 0x0017, 0x0223, 0x0311, 0x0071, 0x0047, 0x0113, 0x0322};
static const uint8_t  kinds[8]   = {0, 2, 3, 7, 9, 11, 15, 19}, paints[7] = {128, 40, 205, 85, 1, 18, 165};

/* Whether a shape has a part there. Behind its lower edge and to its sides there is none. */
static bool block_part(int shape, int row, int col) { return !((row | col) & ~3) && (shapes[shape] >> (row * 4 + col) & 1); }

/* n: the shape, its row and column, the row it wants, its colour, ticks of the flash.
 * cells: the colours of what has fallen, 0 is empty. tints: 1 for full columns. */
static bool block_fits(const light_state *s, int shape, int row, int col) {
    for (int n = 0; n < 16; n++) {
        int r = row + n / 4, c = col + n % 4;
        if ((shapes[shape] >> n & 1) && (c < 0 || r >= s->board->rows || (c < s->board->cols && s->cells[CELL(r, c)]))) return false;
    }
    return true;
}
static void block_next(light_state *s) {
    int kind = light_pick(s, 7), best = 999, rows = s->board->rows, cols = s->board->cols;
    for (int shape = kinds[kind]; shape < kinds[kind + 1]; shape++) {
        for (int row = 0; row < rows; row++) {
            int col = cols, bad = 0;
            if (!block_fits(s, shape, row, col)) continue;
            while (block_fits(s, shape, row, col - 1)) col--;
            for (int n = 0; n < 16; n++) {
                int c = col + n % 4;
                if (!(shapes[shape] >> n & 1)) continue;
                bad += c;
                if (c > 0 && c <= cols && !s->cells[CELL(row + n / 4, c - 1)] && !block_part(shape, n / 4, n % 4 - 1)) bad += 9;
            }
            if (bad >= best) continue;
            best    = bad;
            s->n[0] = shape;
            s->n[3] = row;
        }
    }
    s->n[1] = light_pick(s, rows - 2);
    s->n[2] = cols;
    s->n[4] = paints[kind];
    if (!block_fits(s, s->n[0], s->n[1], cols)) s->n[1] = s->n[3];
}
static void blocks_step(light_state *s) {
    int rows = s->board->rows, cols = s->board->cols, side = light_limit(s->n[3] - s->n[1], 1), to = 0;
    if (s->fresh) s->n[5] = 1;
    if (s->n[5]) {
        /* After the flash the full columns are gone, the others move together. */
        if (--s->n[5]) return;
        for (int c = 0; c < cols; c++) {
            if (s->tints[c]) continue;
            for (int r = 0; r < rows; r++) s->cells[CELL(r, to)] = s->cells[CELL(r, c)];
            to++;
        }
        for (; to < cols; to++) {
            for (int r = 0; r < rows; r++) s->cells[CELL(r, to)] = 0;
        }
        light_fade(s->tints, 1);
        block_next(s);
        return;
    }
    if (side && block_fits(s, s->n[0], s->n[1] + side, s->n[2])) s->n[1] += side;
    if (block_fits(s, s->n[0], s->n[1], s->n[2] - 1)) {
        s->n[2]--;
        return;
    }
    s->n[5] = 1;
    for (int r = 0; r < rows; r++) {
        for (int c = 0; c < cols; c++) {
            if (block_part(s->n[0], r - s->n[1], c - s->n[2])) s->cells[CELL(r, c)] = s->n[4];
        }
        /* The heap has reached the right edge: everything goes. */
        if (s->cells[CELL(r, cols - 3)]) s->n[5] = 8;
    }
    for (int c = 0; c < cols; c++) {
        int full = 1;
        for (int r = 0; r < rows; r++) full &= s->cells[CELL(r, c)] > 0;
        if (full) s->n[5] = most(s->n[5], 4);
        s->tints[c] = full | (s->n[5] >> 3);
    }
}
static ink blocks(light_state *s, spot k, int i) {
    int lies = 0;
    for (int c = k->from; c <= k->to; c++) {
        if (s->n[5] && s->tints[c]) return light_hsv(40, 20, s->n[5] & 1 ? 255 : 60);
        if (block_part(s->n[0], k->row - s->n[1], c - s->n[2])) return light_hsv(s->n[4], 235, 255);
        lies = most(lies, s->cells[CELL(k->row, c)]);
    }
    return lies ? light_hsv(lies, 245, 170) : light_hsv(170, 200, 5);
}
const light_mode light_blocks = {blocks, blocks_step, 0, 110};

/* A round yellow fellow eats dots along the rows with ghosts behind, then turns round and hunts them. */
static ink chase(light_state *s, spot k, int i) {
    static const uint8_t ghosts[3] = {0, 228, 20};
    int  cols = s->board->cols, all = s->board->rows * cols + 14, beat = s->t / 110, hero = beat % (2 * all);
    int  low = k->row * cols + (k->row & 1 ? cols - 1 - k->to : k->from), high = low + k->to - k->from;
    bool back = hero >= all;
    if (back) hero = 2 * all - 1 - hero;
    if (hero >= low && hero <= high) return light_hsv(38, 240, beat & 1 ? 255 : 170);
    for (int n = 0; n < 3; n++) {
        int ghost = back ? hero - 4 - n * 3 + (all - hero) / 8 : hero - 5 - n * 2;
        if (ghost < low || ghost > high || (back && ghost >= hero)) continue;
        return light_hsv(back ? 170 : ghosts[n], 245, back && beat & 2 ? 90 : 235);
    }
    if (!back && low > hero) return light_hsv(28, 90, low & 1 ? 6 : 42);
    return light_hsv(165, 240, 7);
}
const light_mode light_chase = {chase, 0, 0, 0};

/* A car on a night road steers clear of the others. n: its height in 1/16, the lane it wants. dots: the others. */
static void highway_step(light_state *s) {
    int last = s->board->rows - 1, lane = s->fresh ? 2 : s->n[1], best = lane, room[8], want;
    for (int n = 0; n <= last; n++) room[n] = 300;
    for (int n = 0; n < 5; n++) {
        light_dot *d = &s->dots[n];
        if (d->x < -FINE(20) || !d->vx) {
            d->x    = FINE(240 + light_pick(s, 200));
            d->life = light_pick(s, last + 1);
            d->vx   = -26 - light_pick(s, 30);
            d->y    = FINE(d->life * 64 / last);
        }
        light_fly(d);
        if (d->x > FINE(20)) room[d->life] = least(room[d->life], WHOLE(d->x));
    }
    for (int n = most(lane - 1, 0); n <= least(lane + 1, last); n++) {
        if (room[n] > room[best] + 30) best = n;
    }
    want = lane * 1024 / last - s->n[0];
    s->n[0] += light_limit(want, 28);
    s->n[1] = room[lane] < 120 && bare(want) < 60 ? best : lane;
}
static ink highway(light_state *s, spot k, int i) {
    int y = s->n[0] / 16;
    ink c = light_hsv(30, 60, k->row & 1 && ((k->x + s->t / 5) & 63) < 16 ? 26 : 5);
    if (k->x > 44) c = light_add(c, 38, 90, scale(light_near(k, k->x, y, 14), light_clamp(238 - k->x * 2)));
    for (int n = 0; n < 5; n++) c = light_mix(c, light_hsv(0, 255, 255), light_near_dot(k, &s->dots[n], 14));
    return light_mix(c, light_chosen(s, 0, 255), light_near(k, 38, y, 12));
}
const light_mode light_highway = {highway, highway_step, 0, 20};

/* Balls bounce until they are tired, then get a kick. A pressed key kicks those around it. */
static void balls_step(light_state *s) {
    for (int n = 0; n < 5; n++) {
        light_dot *d = &s->dots[n];
        if (s->fresh) {
            d->x   = FINE(20 + n * 46);
            d->y   = FINE(light_pick(s, 40));
            d->vx  = light_pick(s, 60) - 30;
            d->hue = n * 51;
        }
        d->vy += 3;
        light_fly(d);
        if (d->y > FINE(62)) {
            d->y  = FINE(62);
            d->vy = d->vy > 44 ? -d->vy * 7 / 8 : -84 - light_pick(s, 36);
        }
        if (d->x < 0) d->vx = bare(d->vx);
        if (d->x > FINE(224)) d->vx = -bare(d->vx);
    }
}
static void balls_press(light_state *s, spot k, int i) {
    for (int n = 0; n < 5; n++) {
        light_dot *d = &s->dots[n];
        if (light_near_dot(k, d, 5) < 20) continue;
        d->vx = light_limit(d->vx + (WHOLE(d->x) < k->x ? -24 : 24), 60);
        d->vy = -105;
    }
}
static ink balls(light_state *s, spot k, int i) {
    ink c = INK(3, 3, 4);
    for (int n = 0; n < 5; n++) c = light_add(c, s->dots[n].hue, 245, light_near_dot(k, &s->dots[n], 12));
    return c;
}
const light_mode light_balls = {balls, balls_step, balls_press, 20};
