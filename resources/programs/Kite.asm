; Kite: what a Game Boy Color can do. The land goes by at four speeds at once,
; as each line of the picture's moved along by its own amount; and the sky is a
; different colour on every line. Both are changed as each line ends.
; The pad pulls the kite about, and A goes on to another time of day.

        TITLE   "KITE"
        COLOUR  ONLY
        INCLUDE "lib/start.inc"
        INCLUDE "lib/music.inc"

        SECTION "Kite's lines", WRAM0, ALIGN[8]
wAcross: ds 256                 ; how far along each line is
        SECTION "Kite's trail", WRAM0, ALIGN[7]
wTrail: ds 128                  ; where the kite's been: Y and X, 64 times
        SECTION "Kite's memory", WRAM0
wFar:   ds 2                    ; how far it's all gone
wX:     dw                      ; the kite, in 256ths, and how fast it's going
wY:     dw
wGoX:   dw
wGoY:   dw
wPlace: db                      ; how far round the trail it's got
wTurn:  db
wTime:  db                      ; day, dusk or night

        SECTION "Kite's fast memory", HRAM
hSky:   db                      ; the page the sky's in
hStepY: dw                      ; from one dot of the string to the next
hStepX: dw

; The end of each line. The next one's sky goes in both the palettes that it's in.
        SECTION "At each line", ROM0[$48]
        push    af
        push    hl
        ldh     a, [rLY]
        jp      Line
        SECTION "Line", ROM0
Line:   inc     a
        ld      l, a
        ldh     a, [hSky]
        ld      h, a
        ld      a, $80
        ldh     [rBCPS], a
        ld      a, [hl]
        ldh     [rBCPD], a
        inc     h
        ld      a, [hl]
        ldh     [rBCPD], a
        ld      a, $88
        ldh     [rBCPS], a
        dec     h
        ld      a, [hl]
        ldh     [rBCPD], a
        inc     h
        ld      a, [hl]
        ldh     [rBCPD], a
        ld      h, HIGH(wAcross)
        ld      a, [hl]
        ldh     [rSCX], a
        pop     hl
        pop     af
        reti

        SECTION "Kite", ROM0
Main:   ld      a, 1            ; twice the speed
        ldh     [rKEY1], a
        ld      a, P1F_GET_NONE
        ldh     [rP1], a
        stop

        ; Its own hardware copies the tiles, 16 bytes at a time: into the second bank
        ld      a, 1
        ldh     [rVBK], a
        ld      a, BANK(Land)
        ld      [$2000], a
        ld      de, Land
        ld      hl, $8000
        ld      b, LAND_TILES / 2 - 1
        call    Hardware
        ld      hl, $8000 + LAND_TILES / 2 * 16
        ld      de, Land + LAND_TILES / 2 * 16
        ld      b, (LAND_TILES + 1) / 2 - 1
        call    Hardware
        ; Each row's one palette
        ld      hl, _SCRN0
        ld      de, .palettes
.row    ld      a, [de]
        inc     de
        and     a
        jr      z, .rows
        ld      b, 32
.same   ld      [hl+], a
        dec     b
        jr      nz, .same
        jr      .row
.palettes:
        db      8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 10, 10, 10, 11, 11, 11, 0
.rows   xor     a
        ldh     [rVBK], a
        ld      de, LandMap
        ld      hl, _SCRN0
        ld      bc, 32 * 18
        call    Copy
        ld      a, BANK(KitePictures)
        ld      [$2000], a
        ld      de, KitePictures
        ld      hl, $8000
        ld      bc, 16 * 28
        call    Copy

        ld      de, KiteColours
        ld      c, LOW(rOCPS)
        call    SpritePalettes
        call    NextTime
        ld      a, 72
        ld      [wX + 1], a
        ld      a, 24
        ld      [wY + 1], a
        ld      hl, Song
        call    MusicStart
        ld      a, STATF_MODE00
        ldh     [rSTAT], a
        ld      a, LCDCF_ON | LCDCF_BG8000 | LCDCF_BGON | LCDCF_OBJON | LCDCF_OBJ16
        ldh     [rLCDC], a
        xor     a
        ldh     [rIF], a
        ld      a, IEF_VBLANK | IEF_STAT
        ldh     [rIE], a
        ei

Again:  call    Frame
        ldh     a, [hNew]
        and     PAD_A
        call    nz, NextTime
        ld      a, 255          ; as if a line had just ended before the first
        push    af
        push    hl
        ld      hl, .on
        push    hl
        push    af
        push    hl
        di
        jp      Line            ; (which lets interrupts happen again)
.on     pop     hl
        pop     af
        call    Along
        call    Fly
        call    Draw
        call    Music
        jr      Again

; B + 1 lots of 16 bytes from DE to HL.
Hardware:
        ld      a, d
        ldh     [rHDMA1], a
        ld      a, e
        ldh     [rHDMA2], a
        ld      a, h
        ldh     [rHDMA3], a
        ld      a, l
        ldh     [rHDMA4], a
        ld      a, b
        ldh     [rHDMA5], a
        ret

NextTime:
        ld      hl, wTime
        ld      a, [hl]
        inc     a
        cp      3
        jr      c, .is
        xor     a
.is     ld      [hl], a
        ld      hl, .skies
        add     l
        ld      l, a
        ld      a, [hl]
        ldh     [hSky], a
        ld      d, a
        inc     d
        inc     d
        ld      e, 0
        jp      Palettes
        ALIGN   2
.skies  db      HIGH(Night), HIGH(Dusk), HIGH(Day)

; Works out how far along each line should be: the nearer, the further.
Along:  ld      hl, wFar
        ld      a, [hl]
        add     1
        ld      [hl+], a
        jr      nc, .same
        inc     [hl]
.same   ld      a, [hl-]
        ld      d, a
        ld      e, [hl]         ; DE is where the field is, halved
        ld      hl, wAcross
        ld      b, 56           ; the clouds
        ld      a, e
        srl     d
        rra
        srl     d
        rra
        ld      c, a
        call    .fill
        ld      a, [wFar + 1]
        rra
        ld      a, [wFar]
        rra
        ld      c, a
        ld      b, 40
        call    .fill
        ld      a, [wFar]
        ld      c, a
        ld      b, 24
        call    .fill
        ld      a, [wFar]
        add     a
        ld      c, a
        ld      b, 24
.fill   ld      a, c
.more   ld      [hl+], a
        dec     b
        jr      nz, .more
        ret

; The pad pulls it, the wind pushes it, and the air holds it back.
Fly:    ld      hl, wTurn
        inc     [hl]
        ldh     a, [hPad]
        ld      c, a
        ld      de, wGoX
        ld      hl, 0
        bit     4, c
        jr      z, .left
        ld      hl, 40
.left   bit     5, c
        jr      z, .across
        ld      hl, -40
.across ld      a, [wTurn]
        call    .push
        ld      de, wGoY
        ld      hl, 0
        bit     7, c
        jr      z, .up
        ld      hl, 40
.up     bit     6, c
        jr      z, .down
        ld      hl, -40
.down   ld      a, [wTurn]
        add     a
        call    .push

        ld      de, wGoX
        ld      hl, wX
        ld      bc, $0078       ; no further than this
        call    .move
        ld      de, wGoY
        ld      hl, wY
        ld      bc, $0040
        ; and on to:
; Moves what's at HL by what's at DE, stopping at B and C.
.move   ld      a, [de]
        inc     de
        add     [hl]
        ld      [hl+], a
        ld      a, [de]
        adc     [hl]
        cp      240
        jr      nc, .least
        cp      c
        jr      c, .there
        ld      a, c
        jr      .stop
.least  ld      a, b
.stop   ld      [hl], a
        xor     a
        ld      [de], a
        dec     de
        ld      [de], a
        ret
.there  ld      [hl], a
        ret

; To the speed at DE: adds HL and some wind, by A, and takes off a 32nd.
.push   push    de
        and     $7F             ; the wind
        add     LOW(Wind)
        ld      e, a
        ld      a, HIGH(Wind)
        adc     0
        ld      d, a
        ld      a, [de]
        ld      e, a
        rla
        sbc     a
        ld      d, a
        add     hl, de
        pop     de
        ld      a, [de]
        inc     de
        ld      b, a
        ld      a, [de]
        push    de
        ld      d, a
        ld      e, b
        add     hl, de          ; HL is the new speed: DE to be a 32nd of the old, the other way
        ld      a, e
        ld      b, 5
.less   sra     d
        rra
        dec     b
        jr      nz, .less
        cpl
        ld      e, a
        ld      a, d
        cpl
        ld      d, a
        inc     de
        add     hl, de
        pop     de
        ld      a, h
        ld      [de], a
        dec     de
        ld      a, l
        ld      [de], a
        ret
Wind:   sine    128, 9

Draw:   ; Where it's been
        ld      hl, wPlace
        ld      a, [hl]
        add     2
        and     127
        ld      [hl], a
        ld      l, a
        ld      h, HIGH(wTrail)
        ld      a, [wY + 1]
        ld      b, a
        add     38
        ld      [hl+], a
        ld      a, [wX + 1]
        ld      c, a
        add     20
        ld      [hl], a

        ; The kite's eight: B and C are its corner
        ld      de, wSprites
        ld      hl, .kite
.part   ld      a, [hl+]
        cp      $80
        jr      z, .tail
        add     b
        ld      [de], a
        inc     e
        ld      a, [hl+]
        add     c
        ld      [de], a
        inc     e
        ld      a, [hl+]
        ld      [de], a
        inc     e
        ld      a, [hl+]
        ld      [de], a
        inc     e
        jr      .part

        ; Its tail: each bow's where it was some frames ago, and some way lower
.tail   ld      a, [wPlace]
        ld      l, a
        ld      h, HIGH(wTrail)
        ld      b, 6
.bow    ld      a, l
        sub     8
        and     127
        ld      l, a
        push    hl
        ld      a, 7
        sub     b
        add     a
        add     a
        add     a
        add     [hl]
        ld      [de], a
        inc     e
        inc     l
        push    bc
        ld      a, b            ; and a wave goes down it
        add     a
        add     a
        add     a
        add     a
        ld      c, a
        ld      a, [wTurn]
        add     a
        add     a
        add     c
        and     $7F
        ld      c, [hl]
        add     LOW(Wind)
        ld      l, a
        ld      a, HIGH(Wind)
        adc     0
        ld      h, a
        ld      a, [hl]
        sra     a
        add     c
        ld      [de], a
        inc     e
        pop     bc
        ld      a, 16
        ld      [de], a
        inc     e
        ld      a, b
        and     1
        ld      [de], a
        inc     e
        pop     hl
        dec     b
        jr      nz, .bow

        ; The string, from the kite's middle to a hand: a dot for each 16th of the way
        push    de
        ld      a, [wY + 1]
        add     28
        ld      b, a
        ld      a, 125
        sub     b
        ld      hl, hStepY
        call    .sixteenth
        ld      a, [wX + 1]
        add     20
        ld      c, a
        ld      a, 93
        sub     c
        call    .sixteenth
        pop     de
        ld      h, d
        ld      l, e
        ld      d, b            ; D and C are where a dot is; B and E the parts of 256
        ld      b, 0
        ld      e, b
        ld      a, 15
.dot    push    af
        ldh     a, [hStepY]
        add     b
        ld      b, a
        ldh     a, [hStepY + 1]
        adc     d
        ld      d, a
        ld      [hl+], a
        ldh     a, [hStepX]
        add     e
        ld      e, a
        ldh     a, [hStepX + 1]
        adc     c
        ld      c, a
        ld      [hl+], a
        ld      a, 18
        ld      [hl+], a
        ld      a, 2
        ld      [hl+], a
        pop     af
        dec     a
        jr      nz, .dot
        ld      d, h
        ld      e, l

        ; Who's holding it
        ld      hl, .child
        ld      b, 16
.who    ld      a, [hl+]
        ld      [de], a
        inc     e
        dec     b
        jr      nz, .who
        ret
; A 16th of A, which can be less than 0, to HL.
.sixteenth:
        swap    a
        ld      e, a
        and     $F0
        ld      [hl+], a
        ld      a, e
        and     $0F
        bit     3, a
        jr      z, .more
        or      $F0
.more   ld      [hl+], a
        ret
.kite   db      16, 8, 0, 0,  16, 16, 2, 0,  16, 24, 4, 0,  16, 32, 6, 0
        db      32, 8, 8, 0,  32, 16, 10, 0,  32, 24, 12, 0,  32, 32, 14, 0,  $80
.child  db      126, 82, 20, 2,  126, 90, 22, 2,  142, 82, 24, 2,  142, 90, 26, 2

; Three in a bar.
Song:   db      9, $ED
        dw      .tune, .under, .bass, .drum
        db      $FF, $FF, $EE, $DC, $BA, $98, $76, $54, $32, $10, $00, $00, $00, $12, $58, $BE
.tune   db      $40, $C4
        db      67,3, 72,3, 76,3, 74,2, 72,1, 69,3, 72,3, 67,6
        db      67,3, 72,3, 76,3, 79,2, 76,1, 74,9, 0,3
        db      77,3, 76,3, 74,3, 72,2, 74,1, 76,3, 72,3, 69,6
        db      71,3, 74,3, 79,3, 77,2, 74,1, 72,9, 0,3
        db      $FF
.under  db      $80, $62
        db      0,1, 64,1, 67,1, 0,1, 64,1, 67,1, 0,1, 65,1, 69,1, 0,1, 64,1, 67,1, 0,1, 64,1, 67,1, 0,1, 64,1, 67,1, 0,1, 62,1, 67,1, 0,1, 62,1, 67,1
        db      0,1, 65,1, 69,1, 0,1, 65,1, 69,1, 0,1, 64,1, 67,1, 0,1, 64,1, 69,1, 0,1, 62,1, 67,1, 0,1, 62,1, 65,1, 0,1, 64,1, 67,1, 0,1, 64,1, 67,1
        db      $FF
.bass   db      $20, 0
        db      48,2, 0,1, 48,2, 0,1, 41,2, 0,1, 48,2, 0,1, 48,2, 0,1, 45,2, 0,1, 43,2, 0,1, 43,2, 0,1
        db      41,2, 0,1, 41,2, 0,1, 48,2, 0,1, 45,2, 0,1, 43,2, 0,1, 43,2, 0,1, 48,2, 0,1, 48,2, 0,1
        db      $FF
.drum   db      $41, 0
        db      $46,1, $14,1, $14,1, $FF

        INCLUDE "lib/kite.inc"
