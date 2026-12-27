; Hello: the smallest of the three, for the first, grey console. A pattern
; that slides and sways, some letters and a ball that bounce, and a tune.
; The pad pushes the pattern; A changes its greys, and Start stops the tune.

        TITLE   "HELLO"
        INCLUDE "lib/start.inc"
        INCLUDE "lib/music.inc"

DEF FLOOR EQU 104               ; where the ball bounces

        SECTION "Hello's memory", WRAM0
wGoX:   db                      ; which way the pattern's going
wGoY:   db
wTurn:  db                      ; how far round the letters are
wBallX: db
wBallGo: db
wBallY: dw                      ; in 256ths
wFall:  dw
wGreys: db

        SECTION "Hello's fast memory", HRAM
hSlide: db                      ; where the pattern's got to
hSway:  db

; The end of each line: the next is moved along a bit, by what the wave says.
        SECTION "At each line", ROM0[$48]
        push    af
        push    hl
        ldh     a, [rLY]
        jp      Line
        SECTION "Line", ROM0
Line:   ld      l, a
        ldh     a, [hSway]
        add     l
        and     63
        ld      l, a
        ld      h, HIGH(Wave)
        ldh     a, [hSlide]
        add     [hl]
        ldh     [rSCX], a
        pop     hl
        pop     af
        reti
        SECTION "Wave", ROM0, ALIGN[8]
Wave:   sine    64, 5

        SECTION "Hello", ROM0
Main:   ld      de, Weave
        ld      hl, $8B00       ; tiles $B0 to $BF
        ld      bc, 256
        call    Copy
        ld      de, Letters
        ld      hl, $8000
        ld      bc, 64 * 4
        call    Copy
        ld      de, Ball
        ld      hl, $8000 + 64 * 4
        ld      bc, 64
        call    Copy

        ; The pattern, all over
        ld      hl, _SCRN0
        ld      b, 0            ; row
.row    ld      c, 32
.column ld      a, l            ; which across: 0 to 3
        and     3
        ld      d, a
        ld      a, b
        and     3
        add     a
        add     a
        add     d
        add     $B0
        ld      [hl+], a
        dec     c
        jr      nz, .column
        inc     b
        bit     5, b
        jr      z, .row

        ; and words under it, in the window
        ld      hl, _SCRN1
        ld      bc, 64
        ld      a, " "
        call    Fill
        ld      de, Words
        ld      hl, _SCRN1 + 32 + 1
        call    Print
        ld      a, 128
        ldh     [rWY], a
        ld      a, 7
        ldh     [rWX], a

        ld      a, 1
        ld      [wGoX], a
        ld      [wGoY], a
        ld      [wBallGo], a
        ld      a, 40
        ld      [wBallX], a
        ld      a, 60
        ld      [wBallY + 1], a
        xor     a
        call    Greys
        ld      hl, Song
        call    MusicStart
        ld      a, STATF_MODE00
        ldh     [rSTAT], a
        ld      a, LCDCF_ON | LCDCF_BG8000 | LCDCF_BGON | LCDCF_OBJON | LCDCF_OBJ16 | LCDCF_WINON | LCDCF_WIN9C00
        ldh     [rLCDC], a
        xor     a
        ldh     [rIF], a
        ld      a, IEF_VBLANK | IEF_STAT
        ldh     [rIE], a
        ei

Again:  call    Frame
        ld      hl, hSway
        inc     [hl]
        call    Slide
        call    Bounce
        call    MoveBall
        call    Music
        ldh     a, [hNew]
        bit     0, a            ; A
        jr      z, .same
        ld      a, [wGreys]
        inc     a
        and     3
        call    Greys
.same   ldh     a, [hNew]
        and     PAD_START
        jr      z, Again
        ld      a, [wStep]
        and     a
        ld      hl, Song
        jr      nz, .stop
        call    MusicStart
        jr      Again
.stop   call    MusicStop
        jr      Again

; The pad says which way the pattern's to go. It goes on that way.
Slide:  ldh     a, [hPad]
        ld      b, a
        and     $F0
        jr      z, .go
        xor     a
        bit     4, b
        jr      z, .left
        dec     a
.left   bit     5, b
        jr      z, .across
        inc     a
.across ld      [wGoX], a
        xor     a
        bit     6, b
        jr      z, .down
        inc     a
.down   bit     7, b
        jr      z, .along
        dec     a
.along  ld      [wGoY], a
.go     ld      a, [wGoX]
        ld      hl, hSlide
        add     [hl]
        ld      [hl], a
        ld      a, [wGoY]
        ld      hl, rSCY
        add     [hl]
        ld      [hl], a
        ret

; H, E, L, L and O, each a bit behind the last.
Bounce: ld      hl, wTurn
        inc     [hl]
        ld      a, [hl]
        ld      c, a
        ld      hl, wSprites
        ld      de, Letter
.next   ld      a, [de]         ; where it is across
        and     a
        ret     z
        ld      b, a
        push    de
        ld      a, c
        and     63
        ld      e, a
        ld      d, HIGH(Wave)
        ld      a, [de]
        add     a
        add     44
        pop     de
        inc     de
        ld      [hl+], a        ; two sprites side by side
        ld      [hl], b
        inc     l
        push    af
        ld      a, [de]
        ld      [hl+], a
        xor     a
        ld      [hl+], a
        pop     af
        ld      [hl+], a
        ld      a, b
        add     8
        ld      [hl+], a
        ld      a, [de]
        inc     de
        add     2
        ld      [hl+], a
        xor     a
        ld      [hl+], a
        ld      a, c
        sub     7
        ld      c, a
        jr      .next
Letter: db      24, 0,  51, 4,  78, 8,  105, 8,  132, 12,  0

; The ball falls faster and faster, until it's at the bottom, and then the other way.
MoveBall:
        ld      hl, wBallX
        ld      a, [wBallGo]
        add     [hl]
        ld      [hl], a
        cp      8
        jr      z, .turn
        cp      152
        jr      nz, .fall
.turn   ld      a, [wBallGo]
        cpl
        inc     a
        ld      [wBallGo], a
.fall   ld      a, [wFall]
        ld      l, a
        ld      a, [wFall + 1]
        ld      h, a
        ld      de, 48
        add     hl, de
        ld      a, l
        ld      [wFall], a
        ld      a, h
        ld      [wFall + 1], a
        ld      a, [wBallY]
        add     l
        ld      [wBallY], a
        ld      a, [wBallY + 1]
        adc     h
        cp      FLOOR
        jr      c, .there
        ld      a, LOW(-1250)   ; up again
        ld      [wFall], a
        ld      a, HIGH(-1250)
        ld      [wFall + 1], a
        ld      a, FLOOR
.there  ld      [wBallY + 1], a
        add     16
        ld      b, a
        ld      a, [wBallX]
        ld      c, a
        ld      hl, wSprites + 40
        ld      d, 16
        call    .half
        ld      a, c
        add     8
        ld      c, a
        ld      d, 18
.half   ld      a, b
        ld      [hl+], a
        ld      a, c
        ld      [hl+], a
        ld      a, d
        ld      [hl+], a
        xor     a
        ld      [hl+], a
        ret

; The set of greys in A.
Greys:  ld      [wGreys], a
        ld      hl, .sets
        add     l
        ld      l, a
        ld      a, [hl]
        ldh     [rBGP], a
        ld      a, %11010000    ; (the letters and the ball stay as they are)
        ldh     [rOBP0], a
        ret
        ALIGN   2
.sets   db      %11100100, %00011011, %11000110, %11010010

Words:  db      "HELLO FROM MACBOY!", 0

; Slow and round, over a bass that walks.
Song:   db      8, $DE
        dw      .tune, .under, .bass, .drum
        db      $01, $23, $45, $67, $89, $AB, $CD, $EF, $FE, $DC, $BA, $98, $76, $54, $32, $10
.tune   db      $80, $A3
        db      76,2, 79,1, 81,3, 79,2, 76,2, 74,2, 72,4,  74,2, 76,1, 79,3, 76,2, 74,6, 0,2
        db      76,2, 79,1, 81,3, 84,2, 81,2, 79,2, 76,4,  74,2, 76,1, 74,3, 72,2, 72,6, 0,2
        db      $FF
.under  db      $40, $52
        db      60,1, 64,1, 67,1, 64,1, 60,1, 64,1, 67,1, 64,1, 57,1, 60,1, 64,1, 60,1, 57,1, 60,1, 64,1, 60,1
        db      55,1, 59,1, 62,1, 59,1, 55,1, 59,1, 62,1, 59,1, 55,1, 59,1, 62,1, 59,1, 62,1, 65,1, 67,1, 65,1
        db      $FF
.bass   db      $20, 0
        db      48,3, 0,1, 48,2, 55,2, 45,3, 0,1, 45,2, 52,2, 43,3, 0,1, 43,2, 50,2, 43,3, 0,1, 47,2, 50,2
        db      $FF
.drum   db      $51, 0
        db      $14,2, $14,1, $14,1, $46,2, $14,2, $FF

        SECTION "Pictures", ROM0
        INCLUDE "lib/hello.inc"
