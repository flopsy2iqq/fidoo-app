/* Games that play themselves until somebody steers them with W, A, S and D.
 *
 * SPDX-License-Identifier: MIT
 */
#include "kit.h"

/* The ways as steps of the row, and one place further as steps of the column: right, down, left, up. */
static const int8_t ways[5] = {0, 1, 0, -1, 0};

/* A key went down in a game that can be steered. n[6]: the way, with 4 on top until the game has taken notice of it.
 * n[7]: when that was, 0 for never. */
static void steer(light_state *s, spot k, int i) {
    int row = k->row + 3 - s->board->rows, way = 4 - k->from;
    if (row < 0 && way == 2) row++, way++; /* W stands one row above S and right over A */
    if (row || way & ~3) return;
    s->n[6] = way + 4;
    s->n[7] = s->now | 1;
}
/* Nine seconds after the last press the game goes on by itself. */
static bool steered(const light_state *s) { return s->n[7] && s->now + 1 - s->n[7] < 9000; }
/* The way that was pressed since the last call, or less than 0. */
static int pressed(light_state *s) {
    int way = s->n[6] - 4;
    if (way >= 0) s->n[6] = way;
    return way;
}

/* The rows and columns go round: whoever leaves the keyboard comes back on the other side. */
static int around(int v, int all) { return (v + all) % all; }
/* Takes a step with n[0] and n[1], the row and the column. */
static void walk(light_state *s, int way) {
    s->n[0] = around(s->n[0] + ways[way], s->board->rows);
    s->n[1] = around(s->n[1] + ways[way + 1], s->board->cols);
}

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
 * ticks until it starts again. dots: the last way. */
static bool snake_free(const light_state *s, int row, int col) {
    return s->cells[CELL(around(row, s->board->rows), around(col, s->board->cols))] < 2;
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
    int closest = 999, best = s->n[6] & 3, last = s->dots[0].life;
    if (!s->n[2] || s->n[5]) {
        if (s->n[5] && --s->n[5]) return;
        light_fade(s->cells, 255);
        s->n[0] = light_pick(s, s->board->rows);
        s->n[1] = light_pick(s, s->board->cols);
        s->n[2] = 4;
        snake_food(s);
    }
    if ((best ^ last) == 2) best = last; /* nobody turns round on the spot */
    for (int turn = 0; turn < 4; turn++) {
        int row = s->n[0] + ways[turn], col = s->n[1] + ways[turn + 1], far = 100;
        if (!snake_free(s, row, col) || (steered(s) && turn != best)) continue;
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
    walk(s, best);
    s->dots[0].life                  = best;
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
const light_mode light_snake = {snake, snake_step, steer, 170};

/* Two rackets and a ball that gets faster until somebody misses. W and S move the one on the left.
 * n: the rackets, ticks until the ball comes, the side that missed. */
static void pong_step(light_state *s) {
    light_dot *d    = &s->dots[0];
    int        side = d->vx > 0, way = pressed(s), off, held;
    if (s->fresh) {
        s->n[0] = s->n[1] = 32;
        s->n[2] = 1;
    }
    if (way > 0 && way & 1) s->n[0] = most(least(s->n[0] + 32 - way * 16, 64), 0);
    held = s->n[0];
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
    if (steered(s)) s->n[0] = held;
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
const light_mode light_pong = {pong, pong_step, steer, 20};

/* Blocks fall to the left. W and S move them, D turns them, A drops them.
 * Every nibble of a shape is a row, every bit of it a column. */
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
    int rows = s->board->rows, cols = s->board->cols, side = light_limit(s->n[3] - s->n[1], 1), to = 0, way;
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
    way = pressed(s);
    if (steered(s)) {
        side = way > 0 && way & 1 ? 2 - way : 0;
        if (!way) {
            int shape = s->n[0] + 1;
            for (int n = 0; n < 7; n++) {
                if (kinds[n + 1] == shape) shape = kinds[n];
            }
            if (block_fits(s, shape, s->n[1], s->n[2])) s->n[0] = shape;
        }
        while (way == 2 && block_fits(s, s->n[0], s->n[1], s->n[2] - 1)) s->n[2]--;
        s->n[3] = s->n[1] + side;
    }
    if (side && block_fits(s, s->n[0], s->n[1] + side, s->n[2])) s->n[1] += side;
    /* Somebody who has to think gets four times as long. */
    if (steered(s) && ++s->dots[0].life & 3) return;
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
const light_mode light_blocks = {blocks, blocks_step, steer, 110};

/* A round yellow fellow eats the dots, and two ghosts are after him.
 * cells: 1 where the dot is gone. n: his row, column and way, ticks of the flash. dots: row and column of the ghosts. */
static void chase_step(light_state *s) {
    int rows = s->board->rows, cols = s->board->cols, best = s->n[6] & 3, lowest = 999, left = 0;
    if (s->fresh) s->n[5] = 1;
    if (s->n[5]) {
        if (--s->n[5]) return;
        light_fade(s->cells, 1);
        s->n[0] = s->n[1] = 0;
        for (int n = 0; n < 2; n++) {
            s->dots[n].x = n ? rows - 1 : rows / 2;
            s->dots[n].y = cols - 1;
        }
    }
    /* By himself he looks for dots, keeps away from the ghosts and likes to go straight on. */
    for (int turn = 0; turn < 4 && !steered(s); turn++) {
        int row = around(s->n[0] + ways[turn], rows), col = around(s->n[1] + ways[turn + 1], cols);
        int bad = s->cells[CELL(row, col)] * 4 + (turn != s->n[2]);
        for (int n = 0; n < 2; n++) bad += less(5, bare(row - s->dots[n].x) + bare(col - s->dots[n].y)) * 5;
        if (bad < lowest) {
            lowest = bad;
            best   = turn;
        }
    }
    s->n[2] = best;
    walk(s, best);
    s->cells[CELL(s->n[0], s->n[1])] = 1;
    for (int n = 0; n < 2; n++) {
        light_dot *d = &s->dots[n];
        /* They are slower than he is, and they come from both sides of a corner. */
        for (int turn = 0; turn < 2; turn++) {
            int down = s->n[0] - d->x, right = s->n[1] - d->y;
            if (!(down | right)) s->n[5] = 8;
            if (turn || light_random(s) < 100) continue;
            if (down && (!right || light_random(s) & 1)) {
                d->x += light_limit(down, 1);
            } else {
                d->y += light_limit(right, 1);
            }
        }
    }
    for (int i = 0; i < s->board->keys; i++) left += !light_cell(s->cells, &s->board->spots[i]);
    if (!left) s->n[5] = 8;
}
static ink chase(light_state *s, spot k, int i) {
    if (k->row == s->n[0] && k->from <= s->n[1] && k->to >= s->n[1]) return light_hsv(s->n[5] & 1 ? 0 : 38, 240, 255);
    for (int n = 0; n < 2; n++) {
        const light_dot *d = &s->dots[n];
        if (k->row == d->x && k->from <= d->y && k->to >= d->y) return light_hsv(n ? 228 : 0, 245, 235);
    }
    return light_cell(s->cells, k) ? light_hsv(165, 240, 7) : light_hsv(28, 90, 42);
}
const light_mode light_chase = {chase, chase_step, steer, 210};

/* A car on a night road steers clear of the others, or W and S steer it.
 * n: its height in 1/16, the lane it wants, ticks of the flash after a crash. dots: the others. */
static void highway_step(light_state *s) {
    int last = s->board->rows - 1, lane = s->fresh ? 2 : s->n[1], best = lane, way = pressed(s), room[8], want;
    if (s->n[2] && --s->n[2]) return;
    if (way > 0 && way & 1) lane = most(least(lane + 2 - way, last), 0);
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
        if (steered(s) && light_far(WHOLE(d->x) - 38, WHOLE(d->y) - s->n[0] / 16) < 12) {
            s->n[2] = 50;
            d->vx   = 0;
        }
        if (d->x > FINE(20)) room[d->life] = least(room[d->life], WHOLE(d->x));
    }
    for (int n = most(lane - 1, 0); n <= least(lane + 1, last); n++) {
        if (room[n] > room[best] + 30) best = n;
    }
    want = lane * 1024 / last - s->n[0];
    s->n[0] += light_limit(want, 28);
    s->n[1] = !steered(s) && room[lane] < 120 && bare(want) < 60 ? best : lane;
}
static ink highway(light_state *s, spot k, int i) {
    int y = s->n[0] / 16;
    ink c = light_hsv(30, 60, k->row & 1 && ((k->x + s->t / 5) & 63) < 16 ? 26 : 5);
    if (s->n[2]) return light_hsv(0, 255, s->n[2] * 5);
    if (k->x > 44) c = light_add(c, 38, 90, scale(light_near(k, k->x, y, 14), light_clamp(238 - k->x * 2)));
    for (int n = 0; n < 5; n++) c = light_mix(c, light_hsv(0, 255, 255), light_near_dot(k, &s->dots[n], 14));
    return light_mix(c, light_chosen(s, 0, 255), light_near(k, 38, y, 12));
}
const light_mode light_highway = {highway, highway_step, steer, 20};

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
