// SHA-256 with the SHA extensions, as Intel describes them ("Intel SHA Extensions", 2013). System V calling
// convention, Intel syntax, legacy SSE instructions on XMM registers only (see xts.s).
// rdi = state (a..h, 32 bits each), rsi = data, rdx = blocks of 64 bytes (not 0), rcx = the 64 constants, aligned,
// followed by the mask that turns the byte order of a word around.
.globl ultar_ni_sha256_blocks
ultar_ni_sha256_blocks:
    movdqa xmm8, [rcx + 256]
    movdqu xmm7, [rdi]
    movdqu xmm2, [rdi + 16]
    pshufd xmm7, xmm7, 0xb1
    pshufd xmm2, xmm2, 0x1b
    movdqa xmm1, xmm7
    palignr xmm1, xmm2, 8
    pblendw xmm2, xmm7, 0xf0

    // four rounds with the words in xmm\w
    .macro ULTAR_NI_ROUNDS w, at
    movdqa xmm0, xmm\w
    paddd xmm0, [rcx + \at]
    sha256rnds2 xmm2, xmm1
    pshufd xmm0, xmm0, 0x0e
    sha256rnds2 xmm1, xmm2
    .endm
    // finishes the words that follow those in \w; \a: the ones right before \w, \b: the oldest ones, which become them
    .macro ULTAR_NI_WORDS w, a, b
    movdqa xmm7, xmm\w
    palignr xmm7, xmm\a, 4
    paddd xmm\b, xmm7
    sha256msg2 xmm\b, xmm\w
    .endm
1:
    movdqa xmm9, xmm1
    movdqa xmm10, xmm2
    movdqu xmm3, [rsi]
    pshufb xmm3, xmm8
    movdqu xmm4, [rsi + 16]
    pshufb xmm4, xmm8
    movdqu xmm5, [rsi + 32]
    pshufb xmm5, xmm8
    movdqu xmm6, [rsi + 48]
    pshufb xmm6, xmm8
    ULTAR_NI_ROUNDS 3, 0
    ULTAR_NI_ROUNDS 4, 16
    sha256msg1 xmm3, xmm4
    ULTAR_NI_ROUNDS 5, 32
    sha256msg1 xmm4, xmm5
    ULTAR_NI_ROUNDS 6, 48
    ULTAR_NI_WORDS 6, 5, 3
    sha256msg1 xmm5, xmm6
    ULTAR_NI_ROUNDS 3, 64
    ULTAR_NI_WORDS 3, 6, 4
    sha256msg1 xmm6, xmm3
    ULTAR_NI_ROUNDS 4, 80
    ULTAR_NI_WORDS 4, 3, 5
    sha256msg1 xmm3, xmm4
    ULTAR_NI_ROUNDS 5, 96
    ULTAR_NI_WORDS 5, 4, 6
    sha256msg1 xmm4, xmm5
    ULTAR_NI_ROUNDS 6, 112
    ULTAR_NI_WORDS 6, 5, 3
    sha256msg1 xmm5, xmm6
    ULTAR_NI_ROUNDS 3, 128
    ULTAR_NI_WORDS 3, 6, 4
    sha256msg1 xmm6, xmm3
    ULTAR_NI_ROUNDS 4, 144
    ULTAR_NI_WORDS 4, 3, 5
    sha256msg1 xmm3, xmm4
    ULTAR_NI_ROUNDS 5, 160
    ULTAR_NI_WORDS 5, 4, 6
    sha256msg1 xmm4, xmm5
    ULTAR_NI_ROUNDS 6, 176
    ULTAR_NI_WORDS 6, 5, 3
    sha256msg1 xmm5, xmm6
    ULTAR_NI_ROUNDS 3, 192
    ULTAR_NI_WORDS 3, 6, 4
    sha256msg1 xmm6, xmm3
    ULTAR_NI_ROUNDS 4, 208
    ULTAR_NI_WORDS 4, 3, 5
    ULTAR_NI_ROUNDS 5, 224
    ULTAR_NI_WORDS 5, 4, 6
    ULTAR_NI_ROUNDS 6, 240
    paddd xmm1, xmm9
    paddd xmm2, xmm10
    add rsi, 64
    dec rdx
    jnz 1b

    pshufd xmm1, xmm1, 0x1b
    pshufd xmm2, xmm2, 0xb1
    movdqa xmm7, xmm1
    pblendw xmm1, xmm2, 0xf0
    palignr xmm2, xmm7, 8
    movdqu [rdi], xmm1
    movdqu [rdi + 16], xmm2
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7, 9, 10
    pxor xmm\n, xmm\n
    .endr
    ret
