// AES-256 for XTS with AES-NI, eight blocks at a time. System V calling convention, Intel syntax. Only legacy SSE
// instructions on XMM registers: they leave the upper halves of the YMM registers alone, and the entries of the
// kernel save and restore XMM (trap.rs) - the wide VEX forms would not be safe there.

// Round keys: rdi = key (32 bytes), rsi = 15 round keys to encrypt, rdx = 15 round keys to decrypt.
.globl ultar_ni_aes256_keys
ultar_ni_aes256_keys:
    movdqu xmm1, [rdi]
    movdqu xmm3, [rdi + 16]
    movdqu [rsi], xmm1
    movdqu [rsi + 16], xmm3
    .macro ULTAR_NI_KEY rcon, at
    aeskeygenassist xmm2, xmm3, \rcon
    pshufd xmm2, xmm2, 0xff
    movdqa xmm4, xmm1
    .rept 3
    pslldq xmm4, 4
    pxor xmm1, xmm4
    .endr
    pxor xmm1, xmm2
    movdqu [rsi + \at], xmm1
    .endm
    .macro ULTAR_NI_KEY_B at
    aeskeygenassist xmm2, xmm1, 0
    pshufd xmm2, xmm2, 0xaa
    movdqa xmm4, xmm3
    .rept 3
    pslldq xmm4, 4
    pxor xmm3, xmm4
    .endr
    pxor xmm3, xmm2
    movdqu [rsi + \at], xmm3
    .endm
    ULTAR_NI_KEY 0x01, 32
    ULTAR_NI_KEY_B 48
    ULTAR_NI_KEY 0x02, 64
    ULTAR_NI_KEY_B 80
    ULTAR_NI_KEY 0x04, 96
    ULTAR_NI_KEY_B 112
    ULTAR_NI_KEY 0x08, 128
    ULTAR_NI_KEY_B 144
    ULTAR_NI_KEY 0x10, 160
    ULTAR_NI_KEY_B 176
    ULTAR_NI_KEY 0x20, 192
    ULTAR_NI_KEY_B 208
    ULTAR_NI_KEY 0x40, 224
    // to decrypt: the same keys in reverse order, the inner ones through InvMixColumns
    movdqu xmm1, [rsi + 224]
    movdqu [rdx], xmm1
    lea r10, [rsi + 208]
    lea r11, [rdx + 16]
    mov eax, 13
2:
    movdqu xmm1, [r10]
    aesimc xmm1, xmm1
    movdqu [r11], xmm1
    sub r10, 16
    add r11, 16
    dec eax
    jnz 2b
    movdqu xmm1, [rsi]
    movdqu [r11], xmm1
    pxor xmm1, xmm1
    pxor xmm2, xmm2
    pxor xmm3, xmm3
    pxor xmm4, xmm4
    ret

// XTS over sectors of 512 bytes: rdi = round keys of the data (encrypt or decrypt), rsi = data, rdx = sectors,
// rcx = round keys of the tweak (encrypt), r8 = number of the first sector (tweak, little endian, 64 bits),
// r9d = 0 encrypt, 1 decrypt.
.globl ultar_ni_xts_sectors
ultar_ni_xts_sectors:
    sub rsp, 136
    mov eax, 0x87
    movd xmm14, eax
    mov eax, 1
    movd xmm13, eax
    punpcklqdq xmm14, xmm13
    test rdx, rdx
    jz 9f
1:
    movq xmm15, r8
    inc r8
    movdqu xmm8, [rcx]
    pxor xmm15, xmm8
    lea r10, [rcx + 16]
    mov eax, 13
2:
    movdqu xmm8, [r10]
    aesenc xmm15, xmm8
    add r10, 16
    dec eax
    jnz 2b
    movdqu xmm8, [r10]
    aesenclast xmm15, xmm8
    mov r11d, 4
3:
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    movdqa [rsp + 16 * \n], xmm15
    movdqu xmm\n, [rsi + 16 * \n]
    pxor xmm\n, xmm15
    // the tweak times x in GF(2^128)
    movdqa xmm12, xmm15
    psrad xmm12, 31
    paddq xmm15, xmm15
    pshufd xmm12, xmm12, 0x13
    pand xmm12, xmm14
    pxor xmm15, xmm12
    .endr
    movdqu xmm8, [rdi]
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    pxor xmm\n, xmm8
    .endr
    lea r10, [rdi + 16]
    mov eax, 13
    test r9d, r9d
    jnz 5f
4:
    movdqu xmm8, [r10]
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    aesenc xmm\n, xmm8
    .endr
    add r10, 16
    dec eax
    jnz 4b
    movdqu xmm8, [r10]
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    aesenclast xmm\n, xmm8
    .endr
    jmp 6f
5:
    movdqu xmm8, [r10]
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    aesdec xmm\n, xmm8
    .endr
    add r10, 16
    dec eax
    jnz 5b
    movdqu xmm8, [r10]
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    aesdeclast xmm\n, xmm8
    .endr
6:
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    pxor xmm\n, [rsp + 16 * \n]
    movdqu [rsi + 16 * \n], xmm\n
    .endr
    add rsi, 128
    dec r11d
    jnz 3b
    dec rdx
    jnz 1b
9:
    // nothing of keys, tweaks or data stays in the registers or on the stack
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 15
    pxor xmm\n, xmm\n
    .endr
    .irp n, 0, 1, 2, 3, 4, 5, 6, 7
    movdqa [rsp + 16 * \n], xmm0
    .endr
    add rsp, 136
    ret
