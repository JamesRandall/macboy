; What every program here starts with: getting the console ready, a frame at a
; time, the buttons, and copying things about.
;
; Main is where it goes once that's done, with the picture off. If the console's
; a Color, hColour isn't 0.

DEF PAD_A      EQU $01
DEF PAD_B      EQU $02
DEF PAD_SELECT EQU $04
DEF PAD_START  EQU $08
DEF PAD_RIGHT  EQU $10
DEF PAD_LEFT   EQU $20
DEF PAD_UP     EQU $40
DEF PAD_DOWN   EQU $80

        SECTION "Sprites", WRAM0[$C000]
wSprites:: ds 160               ; these are copied to the real ones every frame

        SECTION "Fast memory", HRAM
hColour:: db
hTick::  db                     ; a frame's ended
hPad::   db                     ; what's down,
hNew::   db                     ; and what's only just gone down
hRandom:: dw

        SECTION "At vertical blank", ROM0[$40]
        jp      VBlank

        SECTION "Start", ROM0
Start:  di
        ld      sp, $E000
        ld      b, a            ; the console says which it is in A
.wait   ldh     a, [rLY]
        cp      144
        jr      nz, .wait
        xor     a
        ldh     [rLCDC], a
        ldh     [rNR52], a
        ld      hl, $C000       ; nothing's clear when it's switched on
.clear  ld      [hl+], a
        bit     5, h
        jr      z, .clear
        ld      hl, _HRAM
        ld      c, $7F
.high   ld      [hl+], a
        dec     c
        jr      nz, .high
        ld      hl, $8000
.video  ld      [hl+], a
        bit     5, h
        jr      z, .video
        ld      sp, $E000
        ld      a, b
        cp      $11
        jr      nz, .grey
        ldh     [hColour], a
.grey   ld      a, $5A
        ldh     [hRandom], a
        ld      de, CopyCode    ; sprites are copied by code that isn't in the ROM, which can't be read then
        ld      hl, CopySprites
        ld      bc, CopyCode.end - CopyCode
        call    Copy
        ld      de, Font        ; so a letter's tile has the letter's own number
        ld      hl, $8000 + " " * 16
        ld      bc, 59 * 16
        call    Copy
        jp      Main

VBlank: push    af
        push    bc
        call    CopySprites
        ld      a, 1
        ldh     [hTick], a
        pop     bc
        pop     af
        reti

CopyCode:
        LOAD "Copy sprites", HRAM
CopySprites:
        ld      a, HIGH(wSprites)
        ldh     [rDMA], a
        ld      a, 40
.wait   dec     a
        jr      nz, .wait
        ret
        ENDL
CopyCode.end:

; Waits for the frame to end, then sees to the buttons. There's a little time then to change what's on the screen.
Frame:: halt
        nop
        ldh     a, [hTick]
        and     a
        jr      z, Frame
        xor     a
        ldh     [hTick], a
        ; and on to:
ReadPad::
        ld      a, P1F_GET_DPAD
        call    .half
        swap    a
        ld      b, a
        ld      a, P1F_GET_BTN
        call    .half
        or      b
        ld      b, a
        ld      a, P1F_GET_NONE
        ldh     [rP1], a
        ldh     a, [hPad]
        cpl
        and     b
        ldh     [hNew], a
        ld      a, b
        ldh     [hPad], a
        ret
.half   ldh     [rP1], a
        ldh     a, [rP1]        ; (they take a moment)
        ldh     a, [rP1]
        ldh     a, [rP1]
        cpl
        and     $0F
        ret

; BC bytes from DE to HL.
Copy::  ld      a, [de]
        inc     de
        ld      [hl+], a
        dec     bc
        ld      a, b
        or      c
        jr      nz, Copy
        ret

; BC bytes of A, from HL.
Fill::  ld      d, a
.more   ld      a, d
        ld      [hl+], a
        dec     bc
        ld      a, b
        or      c
        jr      nz, .more
        ret

; Letters from DE to the map at HL, up to a 0.
Print:: ld      a, [de]
        inc     de
        and     a
        ret     z
        ld      [hl+], a
        jr      Print

; Eight palettes at DE, into the background's; or with C as LOW(rOCPS), the sprites'.
Palettes::
        ld      c, LOW(rBCPS)
SpritePalettes::
        ld      a, $80
        ldh     [c], a
        inc     c
        ld      b, 64
.more   ld      a, [de]
        inc     de
        ldh     [c], a
        dec     b
        jr      nz, .more
        ret

; A number in A, that's anybody's guess.
Random::
        push    hl
        ldh     a, [hRandom]
        ld      l, a
        ldh     a, [hRandom + 1]
        ld      h, a
        ld      a, l
        rrca
        rrca
        rrca
        xor     l
        rrca
        rr      h               ; a bit in at the top, that comes from two at the bottom
        rr      l
        ld      a, h
        ldh     [hRandom + 1], a
        ld      a, l
        ldh     [hRandom], a
        add     h
        pop     hl
        ret

        SECTION "Font", ROM0
        INCLUDE "font.inc"
