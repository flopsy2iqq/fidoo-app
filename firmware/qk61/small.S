/* Functions of the C library and of the compiler in 100 bytes instead of 1060. The originals are made for speed, but
 * nothing large is ever copied here, and a division with signs can lean on the one without. test/parts.py runs them.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
    .syntax unified
    .cpu    cortex-m0
    .thumb

    .macro  begin name
    .section .text.\name, "ax", %progbits
    .global \name
    .type   \name, %function
    .thumb_func
\name:
    .endm

    .macro  finish name
    .size   \name, . - \name
    .endm

/* void *memmove(void *to, const void *from, size_t size), and memcpy does the same */
    begin   memmove
    .global memcpy
    .type   memcpy, %function
    .thumb_func
memcpy:
    push    {r4, lr}
    movs    r3, #0
    cmp     r0, r1
    bhi     3f              /* to a higher address: the last byte first */
1:  cmp     r3, r2
    beq     4f
    ldrb    r4, [r1, r3]
    strb    r4, [r0, r3]
    adds    r3, r3, #1
    b       1b
2:  ldrb    r4, [r1, r2]
    strb    r4, [r0, r2]
3:  subs    r2, r2, #1
    bcs     2b
4:  pop     {r4, pc}
    finish  memcpy
    finish  memmove

/* void *memset(void *to, int value, size_t size) */
    begin   memset
    b       2f
1:  strb    r1, [r0, r2]
2:  subs    r2, r2, #1
    bcs     1b
    bx      lr
    finish  memset

/* int memcmp(const void *one, const void *other, size_t size) */
    begin   memcmp
    push    {r4, r5, lr}
    movs    r3, #0
    movs    r4, #0
1:  cmp     r3, r2
    beq     2f
    ldrb    r4, [r0, r3]
    ldrb    r5, [r1, r3]
    adds    r3, r3, #1
    subs    r4, r4, r5
    beq     1b
2:  movs    r0, r4
    pop     {r4, r5, pc}
    finish  memcmp

/* int __aeabi_idiv(int a, int b), and the rest of the division comes back in r1 */
    begin   __aeabi_idivmod
    .global __aeabi_idiv
    .type   __aeabi_idiv, %function
    .thumb_func
__aeabi_idiv:
    .global __divsi3
    .type   __divsi3, %function
    .thumb_func
__divsi3:
    push    {r4, r5, r6, lr}
    asrs    r4, r0, #31     /* all ones if a is negative */
    asrs    r5, r1, #31
    eors    r0, r0, r4
    subs    r0, r0, r4
    eors    r1, r1, r5
    subs    r1, r1, r5
    bl      __aeabi_uidivmod
    eors    r1, r1, r4      /* the rest has the sign of a */
    subs    r1, r1, r4
    eors    r4, r4, r5
    eors    r0, r0, r4
    subs    r0, r0, r4
    pop     {r4, r5, r6, pc}
    finish  __divsi3
    finish  __aeabi_idiv
    finish  __aeabi_idivmod
