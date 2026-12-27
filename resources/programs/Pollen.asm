; Pollen: a little game, for the grey console or a Color.
;
; You're a bee. Gather pollen from the open flowers, three lots at most, and
; take it home to the hive before the sun's gone. The more you bring at once the
; more it's worth, but the slower you'll fly. Mind the wasps: A gets you out of
; their way in a hurry. The best score's kept in the cartridge.

        TITLE   "POLLEN"
        COLOUR  YES
        CARTRIDGE 3             ; an MBC1, with memory and a battery
        SAVES   8
        INCLUDE "lib/start.inc"
        INCLUDE "lib/music.inc"

DEF FLOWERS EQU 6
DEF WASPS   EQU 5               ; at most
DEF HIVE_X  EQU 46
DEF HIVE_Y  EQU 42
DEF GOAL    EQU 12              ; how much honey's a day's work
DEF NOON    EQU 34              ; frames for the sun to go a step
DEF BEE     EQU 0               ; tiles
DEF WASP    EQU 8
DEF SUN     EQU 16
DEF LOAD_   EQU 20
DEF PUFF    EQU 22
DEF LETTERS EQU 24

        SECTION "Saved", SRAM
sMark:  ds 4                    ; "BUZZ", if it's ours
sBest:  ds 2

        SECTION "Pollen's memory", WRAM0
wX:     dw                      ; the bee's middle, in 256ths, and how fast it's going
wY:     dw
wGoX:   dw
wGoY:   dw
wLeft:  db                      ; which way it's facing
wLoad:  db                      ; how much pollen it has
wDash:  db                      ; till it can hurry again
wSafe:  db                      ; till it can be stung again
wHearts: db
wHoney: db
wScore: dw                      ; two digits to a byte, the low ones first
wBest:  dw
wDay:   db
wSun:   db                      ; how far over it's got
wNoon:  db
wScroll: db
wClock: db
wPhase: db                      ; how late it's looking
wPuffX: db
wPuffY: db
wPuff:  db
wShut:  ds FLOWERS              ; how long till each flower's open
wWasps: ds WASPS * 4            ; where across, in 256ths; how high; and how far through its bobbing
wMany:  db                      ; how many of them there are
wBar:   ds 40                   ; what's to be at the bottom

        SECTION "Pollen", ROM0
Main:   ld      a, BANK(Garden)
        ld      [$2000], a
        ld      de, Font
        ld      hl, $9000 + " " * 16
        ld      bc, 59 * 16
        call    Copy
        ld      de, Garden
        ld      hl, $9000
        ld      bc, 32 * 16
        call    Copy
        ld      hl, $9000 + 91 * 16
        ld      bc, 37 * 16
        call    Copy
        ld      hl, $8800
        ld      bc, (GARDEN_TILES - 69) * 16
        call    Copy
        ld      de, Creatures
        ld      hl, $8000
        ld      bc, 44 * 16
        call    Copy
        ld      de, GardenMap
        ld      hl, _SCRN0
        ld      bc, 512
        call    Copy
        ldh     a, [hColour]
        and     a
        jr      z, .grey
        ld      a, 1
        ldh     [rVBK], a
        ld      de, GardenPaint
        ld      hl, _SCRN0
        ld      bc, 512
        call    Copy
        ld      hl, _SCRN1      ; the bar has the last two
        ld      bc, 3           ; (which begins with hearts)
        ld      a, 6
        call    Fill
        ld      bc, 61
        ld      a, 7
        call    Fill
        ; and each flower its own
        ld      de, FlowerPaint
        ld      hl, Flowers
        ld      b, FLOWERS
.paint  push    bc
        ld      a, [hl+]
        ld      c, a
        ld      a, [hl+]
        ld      b, a
        inc     hl
        inc     hl
        ld      a, [de]
        inc     de
        push    hl
        ld      h, b
        ld      l, c
        ld      [hl+], a
        ld      [hl], a
        ld      bc, 31
        add     hl, bc
        ld      [hl+], a
        ld      [hl], a
        pop     hl
        pop     bc
        dec     b
        jr      nz, .paint
        xor     a
        ldh     [rVBK], a
        ld      de, CreatureColours
        ld      c, LOW(rOCPS)
        call    SpritePalettes
.grey   ld      a, %11010000
        ldh     [rOBP0], a
        ld      a, %11100100
        ldh     [rOBP1], a
        ld      a, 128
        ldh     [rWY], a
        ld      a, 7
        ldh     [rWX], a
        call    Early
        call    LoadBest
        ld      a, LCDCF_ON | LCDCF_BG8800 | LCDCF_BGON | LCDCF_OBJON | LCDCF_OBJ16 | LCDCF_WINON | LCDCF_WIN9C00
        ldh     [rLCDC], a
        xor     a
        ldh     [rIF], a
        ld      a, IEF_VBLANK
        ldh     [rIE], a
        ei

; MARK: The title

Title:  ld      hl, TitleSong
        call    MusicStart
        xor     a
        ld      [wScroll], a
        ld      [wSun], a
        ld      hl, wShut
        ld      bc, FLOWERS
        call    Fill
        call    Early
        ld      hl, wBar
        ld      bc, 40
        ld      a, " "
        call    Fill
        ld      de, .best
        ld      hl, wBar + 5
        call    Print
        ld      hl, wBest
        ld      de, wBar + 10
        call    Digits
.again  ld      de, .start      ; it comes and goes
        ld      a, [wClock]
        and     32
        jr      z, .say
        ld      de, .blank
.say    ld      hl, wBar + 24
        call    Print
        call    Tick
        ; The garden slides from side to side,
        ld      a, [wClock]
        ld      b, a
        and     3
        jr      nz, .letters
        ld      hl, wPhase      ; (which isn't otherwise needed here)
        inc     [hl]
        ld      a, [hl]
        bit     7, a
        jr      z, .there
        cpl
.there  cp      96
        jr      c, .slide
        ld      a, 95
.slide  ld      [wScroll], a
        ; the letters bob,
.letters:
        ld      hl, wSprites
        ld      de, .name
.letter ld      a, [de]
        and     a
        jr      z, .bee
        push    de
        inc     de
        ld      c, a
        ld      a, [de]
        ld      e, a            ; its tile
        ld      a, [wClock]
        add     a
        add     c
        call    Bob
        sra     a
        sra     a
        add     60
        bit     4, c            ; every other one's lower: only ten sprites can share a line
        jr      nz, .high
        add     22
.high   ld      b, a
        ld      d, 3
        call    Big
        pop     de
        inc     de
        inc     de
        jr      .letter
        ; and the bee goes round them.
.bee    ld      a, [wClock]
        call    Bob
        add     a
        add     60
        ld      b, a
        ld      a, [wClock]
        ld      c, a
        ld      d, 0
        call    BeeTile
        call    Big
        call    HideRest
        call    Random
        ldh     a, [hNew]
        and     PAD_START | PAD_A
        jp      z, .again
        jp      Begin
.name   db      48, LETTERS, 64, LETTERS + 4, 80, LETTERS + 8, 96, LETTERS + 8, 112, LETTERS + 12, 128, LETTERS + 16, 0
.best   db      "BEST", 0
.start  db      "PRESS  START", 0
.blank  db      "            ", 0

; MARK: The game

Begin:  xor     a
        ld      [wDay], a
        ld      [wScore], a
        ld      [wScore + 1], a
        ld      [wMany], a
        ld      a, 3
        ld      [wHearts], a
        ld      hl, wBar
        ld      bc, 40
        ld      a, " "
        call    Fill
NextDay:
        ld      hl, GameSong
        call    MusicStart
        ld      hl, wDay
        ld      a, [hl]
        inc     a
        daa
        ld      [hl], a
        ld      hl, wMany       ; one more wasp a day
        ld      a, [hl]
        cp      WASPS
        jr      z, .most
        inc     [hl]
.most   ld      hl, wWasps
        ld      b, WASPS
.wasp   xor     a
        ld      [hl+], a
        ld      a, b            ; well away from where the bee begins
        swap    a
        add     a
        add     90
        ld      [hl+], a
        call    Random
        and     63
        add     28
        ld      [hl+], a
        call    Random
        ld      [hl+], a
        dec     b
        jr      nz, .wasp
        xor     a
        ld      [wHoney], a
        ld      [wSun], a
        ld      hl, wShut
        ld      bc, FLOWERS
        call    Fill
        call    Early
        ld      a, NOON
        ld      [wNoon], a
        ld      de, Go
        call    Say
; Back to the hive, with nothing
Again:  xor     a
        ld      hl, wX
        ld      bc, wDash + 1 - wX
        call    Fill
        ld      a, HIVE_X + 18
        ld      [wX + 1], a
        ld      a, HIVE_Y + 6
        ld      [wY + 1], a
        ld      a, 100
        ld      [wSafe], a

Play:   call    Bar
        call    Tick
        call    Fly
        call    Bloom
        call    Gather
        call    Home
        call    Wasps
        call    Daylight
        call    Draw
        ldh     a, [hNew]
        and     PAD_START
        call    nz, Pause
        ld      a, [wHoney]
        cp      GOAL
        jr      nc, .done
        ld      a, [wHearts]
        and     a
        jr      nz, Play

        ; That's all
        call    Bar
        ld      hl, SadSong
        call    MusicStart
        ld      de, Over
        call    Say
        call    KeepBest
        ld      b, 200
        call    Wait
        jp      Title
        ; Enough honey for today
.done   call    Bar
        ld      hl, GladSong
        call    MusicStart
        ld      de, Done
        call    Say
        ld      b, 150
        call    Wait
        jp      NextDay
Go:     db      "FILL IT UP BY DUSK!", 0
Done:   db      "SWEET! IT\'S ALL FULL", 0
Over:   db      "STUNG OUT: GAME OVER", 0

; B frames in which nothing happens but the music.
Wait:   push    bc
        call    Tick
        pop     bc
        dec     b
        jr      nz, Wait
        ret

Pause:  ld      de, .paused
        call    Say
        xor     a
        ldh     [rNR51], a
.wait   call    Frame
        call    Show
        ldh     a, [hNew]
        and     PAD_START
        jr      z, .wait
        ld      a, $FF
        ldh     [rNR51], a
        ld      de, Go
        jr      Say
.paused db      "PAUSED", 0

; Puts what DE says at the bottom. It's twenty letters across.
Say:    ld      hl, wBar + 20
        ld      b, 20
.more   ld      a, [de]
        and     a
        jr      nz, .letter
        ld      a, " "
        jr      .put
.letter inc     de
.put    ld      [hl+], a
        dec     b
        jr      nz, .more
        ret

; A frame: what's to be on the screen goes there first, before it's begun.
Tick:   call    Frame
        call    Show
        ld      a, [wScroll]
        ldh     [rSCX], a
        ld      hl, wClock
        inc     [hl]
        ; One flower's drawn each time: which, by the clock
        ld      a, [hl]
        and     7
        cp      FLOWERS
        jr      nc, .music
        ld      c, a
        ld      b, 0
        ld      hl, wShut
        add     hl, bc
        ld      a, [hl]
        and     a
        ld      de, Open
        jr      z, .open
        ld      de, Shut
.open   ld      hl, Flowers
        add     hl, bc
        add     hl, bc
        add     hl, bc
        add     hl, bc
        ld      a, [hl+]
        ld      h, [hl]
        ld      l, a
        ld      a, [de]
        inc     de
        ld      [hl+], a
        ld      a, [de]
        inc     de
        ld      [hl], a
        ld      bc, 31
        add     hl, bc
        ld      a, [de]
        inc     de
        ld      [hl+], a
        ld      a, [de]
        ld      [hl], a
.music  jp      Music

Show:   ld      de, wBar
        ld      hl, _SCRN1
        call    .line
        ld      hl, _SCRN1 + 32
.line   ld      b, 10
.two    ld      a, [de]
        inc     de
        ld      [hl+], a
        ld      a, [de]
        inc     de
        ld      [hl+], a
        dec     b
        jr      nz, .two
        ret

; Hearts, the score, which day it is, and how much honey there is.
Bar:    ld      hl, wBar
        ld      a, [wHearts]
        ld      c, a
        ld      b, 3
.heart  ld      a, c
        and     a
        ld      a, NO_HEART
        jr      z, .gone
        dec     c
        ld      a, HEART
.gone   ld      [hl+], a
        dec     b
        jr      nz, .heart
        ld      hl, wScore
        ld      de, wBar + 4
        call    Digits
        ld      h, d
        ld      l, e
        inc     hl
        ld      a, "D"
        ld      [hl+], a
        ld      a, [wDay]
        call    Two
        inc     hl
        ld      a, [wHoney]
        ld      c, a
        ld      b, GOAL / 2
.jar    ld      a, c
        cp      2
        jr      c, .some
        ld      a, 2
.some   ld      d, a
        ld      a, c
        sub     d
        ld      c, a
        ld      a, d
        add     HONEY
        ld      [hl+], a
        dec     b
        jr      nz, .jar
        ret

; The number at HL to DE, with a 0 on the end: everything's worth tens.
Digits: inc     hl
        ld      a, [hl-]
        ld      c, [hl]
        ld      h, d
        ld      l, e
        call    Two
        ld      a, c
        call    Two
        ld      a, "0"
        ld      [hl+], a
        ld      d, h
        ld      e, l
        ret
Two:    ld      b, a
        swap    a
        call    .one
        ld      a, b
.one    and     $0F
        add     "0"
        ld      [hl+], a
        ret

; MARK: The bee

Fly:    ld      hl, wDash
        ld      a, [hl]
        and     a
        jr      z, .may
        dec     [hl]
        jr      .on
.may    ldh     a, [hNew]
        and     PAD_A
        jr      z, .on
        ld      [hl], 48
        ld      hl, Whoosh
        call    Noise
.on     ; How hard it can push: less with pollen, and far more in a hurry
        ld      a, [wLoad]
        ld      b, a
        add     a
        add     b
        cpl
        add     24 + 1
        ld      b, a
        ld      a, [wDash]
        cp      38
        jr      c, .push
        ld      b, 96
.push   ldh     a, [hPad]
        ld      c, a
        ld      de, wGoX
        xor     a
        bit     4, c
        jr      z, .left
        ld      [wLeft], a
        ld      a, b
.left   bit     5, c
        jr      z, .across
        ld      a, PAD_LEFT     ; (which is also the bit that turns a sprite round)
        ld      [wLeft], a
        ld      a, b
        cpl
        inc     a
.across call    .faster
        ld      de, wGoY
        ld      a, 3            ; it's not quite weightless
        bit     7, c
        jr      z, .up
        ld      a, b
.up     bit     6, c
        jr      z, .down
        ld      a, b
        cpl
        inc     a
.down   call    .faster
        ld      de, wGoX
        ld      hl, wX
        ld      bc, $08F7
        call    .move
        ld      de, wGoY
        ld      hl, wY
        ld      bc, $0A72
        call    .move
        ; What's seen follows it
        ld      a, [wX + 1]
        sub     80
        jr      nc, .right
        xor     a
.right  cp      96
        jr      c, .scroll
        ld      a, 96
.scroll ld      [wScroll], a
        ret

; To the speed at DE, adds A and takes off a 16th.
.faster ld      l, a
        rla
        sbc     a
        ld      h, a
        push    bc
        ld      a, [de]
        ld      c, a
        inc     de
        ld      a, [de]
        ld      b, a
        add     hl, bc
        ld      a, c
REPT 4
        sra     b
        rra
ENDR
        cpl
        ld      c, a
        ld      a, b
        cpl
        ld      b, a
        inc     bc
        add     hl, bc
        ld      a, h
        ld      [de], a
        dec     de
        ld      a, l
        ld      [de], a
        pop     bc
        ret

; Moves what's at HL by what's at DE, but not past B or C.
.move   ld      a, [de]
        inc     de
        add     [hl]
        ld      [hl+], a
        ld      a, [de]
        adc     [hl]
        cp      b
        jr      c, .least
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

; Sets the carry if the bee's within 10 of B across and C down.
Near:   ld      a, [wX + 1]
        sub     b
        jr      nc, .across
        cpl
        inc     a
.across cp      10
        ret     nc
        ld      a, [wY + 1]
        sub     c
        jr      nc, .down
        cpl
        inc     a
.down   cp      10
        ret

; MARK: Flowers, and the hive

; Shut flowers open in the end.
Bloom:  ld      a, [wClock]
        and     3
        ret     nz
        ld      hl, wShut
        ld      b, FLOWERS
.each   ld      a, [hl]
        and     a
        jr      z, .open
        dec     [hl]
.open   inc     hl
        dec     b
        jr      nz, .each
        ret

Gather: ld      a, [wLoad]
        cp      3
        ret     nc
        ld      hl, Flowers
        ld      de, wShut
        ld      a, FLOWERS
.each   push    af
        inc     hl
        inc     hl
        ld      a, [hl+]
        ld      b, a
        ld      a, [hl+]
        ld      c, a
        ld      a, [de]
        and     a
        jr      nz, .next
        call    Near
        jr      nc, .next
        ld      a, 150          ; ten seconds, before there's more
        ld      [de], a
        push    hl
        push    de
        ld      hl, wLoad
        inc     [hl]
        call    Burst
        ld      hl, Pick
        call    Noise
        pop     de
        pop     hl
.next   inc     de
        pop     af
        dec     a
        jr      nz, .each
        ret

; Bits of pollen fly about, from B and C.
Burst:  ld      a, b
        ld      [wPuffX], a
        ld      a, c
        ld      [wPuffY], a
        ld      a, 20
        ld      [wPuff], a
        ret

; One lot's worth 10, two are 30 and three are 60.
Home:   ld      a, [wLoad]
        and     a
        ret     z
        ld      bc, HIVE_X << 8 | HIVE_Y
        call    Near
        ret     nc
        ld      hl, wLoad
        ld      a, [hl]
        ld      [hl], 0
        ld      hl, wHoney
        ld      b, a
        add     [hl]
        ld      [hl], a
        ld      a, b
        cp      3
        jr      c, .worth
        ld      a, 5
.worth  inc     a               ; 1, 2 and 3 are now 2, 3 and 6
        cp      2
        jr      nz, .add
        ld      a, 1
.add    call    Score
        ld      bc, HIVE_X << 8 | HIVE_Y
        call    Burst
        ld      hl, Pour
        jp      Noise

Score:  ld      hl, wScore
        add     [hl]
        daa
        ld      [hl+], a
        ld      a, [hl]
        adc     0
        daa
        ld      [hl], a
        ret

; MARK: What to mind

Wasps:  ld      hl, wSafe
        ld      a, [hl]
        and     a
        jr      z, .on
        dec     [hl]
.on     ld      hl, wWasps
        ld      a, [wMany]
        ld      d, a
.each   push    de
        ld      a, d            ; every other one goes the other way; and they're faster each day
        rra
        ld      a, [wDay]
        and     15
        ld      e, a
        jr      nc, .left
        swap    a
        add     120
        ld      e, a
        ld      d, 0
        jr      .go
.left   swap    a
        cpl
        sub     100
        ld      e, a
        ld      d, $FF
.go     ld      a, [hl]
        add     e
        ld      [hl+], a
        ld      a, [hl]
        adc     d
        ld      [hl+], a
        ld      b, a
        push    hl
        inc     hl
        inc     [hl]
        ld      a, [hl]
        call    Bob
        pop     hl
        add     [hl]
        ld      c, a
        inc     hl
        inc     hl
        pop     de
        ld      a, [wSafe]
        and     a
        jr      nz, .next
        call    Near
        jr      nc, .next
        ; Stung!
        push    hl
        push    de
        call    Hurt
        pop     de
        pop     hl
.next   dec     d
        jr      nz, .each
        ret

Hurt:   call    Burst
        ld      hl, wHearts
        dec     [hl]
        xor     a
        ld      [wLoad], a
        ld      a, 120
        ld      [wSafe], a
        ld      hl, Sting
        jp      Noise

; How far up or down, A 128ths of the way through bobbing.
Bob:    push    hl
        rra
        and     63
        ld      l, a
        ld      h, HIGH(Wave)
        ld      a, [hl]
        pop     hl
        ret
        SECTION "Wave", ROM0, ALIGN[8]
Wave:   sine    64, 14

        SECTION "Pollen's day", ROM0
Early:  xor     a
        jr      Light
; The sun goes over; and when it's gone, that's a heart lost, and the day has to be had again.
Daylight:
        ld      hl, wNoon
        dec     [hl]
        ret     nz
        ld      [hl], NOON
        ld      hl, wSun
        inc     [hl]
        ld      a, [hl]
        cp      90
        ld      b, 1
        jr      z, .late
        inc     b
        cp      112
        jr      z, .late
        cp      132
        ret     nz
        xor     a
        ld      [hl], a
        ld      [wHoney], a
        ld      hl, wHearts
        dec     [hl]
        ld      hl, Sting
        call    Noise
        ld      de, .night
        call    Say
        jr      Early
.late   dec     a               ; (the second's the last chance)
        ld      a, b
        push    af
        cp      2
        ld      de, .dusk
        call    z, Say
        call    Frame
        pop     af
        jr      Light
.dusk   db      "IT\'S NEARLY DARK", 0
.night  db      "TOO LATE. TRY AGAIN", 0

; How things look: 0, 1 and 2 are day, late, and dusk.
Light:  ld      [wPhase], a
        ld      c, a
        ld      hl, .greys
        add     l
        ld      l, a
        ld      a, [hl]
        ldh     [rBGP], a
        ldh     a, [hColour]
        and     a
        ret     z
        ld      a, c
        rrca                    ; each lot of colours is 64 bytes
        rrca
        ld      e, a
        ld      d, 0
        ld      hl, GardenColours
        add     hl, de
        ld      d, h
        ld      e, l
        jp      Palettes
        ALIGN   2
.greys  db      %11100100, %11100100, %11100101

; MARK: Drawing

; Two sprites side by side, at HL: B and C are where their corner is, as sprites count, E the tile and D how they're to look.
Big:    ld      a, e
        bit     5, d
        jr      z, .left
        add     2               ; the other way round
.left   push    af
        call    .half
        ld      a, c
        add     8
        ld      c, a
        pop     af
        xor     2
.half   ld      [hl], b
        inc     l
        ld      [hl], c
        inc     l
        ld      [hl+], a
        ld      [hl], d
        inc     l
        ret

BeeTile:
        ld      e, BEE
        ld      a, [wClock]
        and     2
        ret     z
        ld      e, BEE + 4
        ret

Draw:   ld      hl, wSprites
        ; The bee: it comes and goes when it's just been hurt
        ld      a, [wScroll]
        ld      b, a
        ld      a, [wX + 1]
        sub     b
        ld      c, a
        ld      a, [wY + 1]
        add     8
        ld      b, a
        ld      a, [wSafe]
        bit     2, a
        jr      nz, .pollen
        push    bc
        ld      a, [wLeft]
        ld      d, a
        call    BeeTile
        call    Big
        pop     bc
        ; and what it's carrying, underneath
.pollen ld      a, [wLoad]
        and     a
        jr      z, .puff
        ld      d, a
        dec     a
        add     a
        cpl
        add     5 + 1
        add     c
        ld      c, a
.lot    ld      a, b
        add     11
        ld      [hl+], a
        ld      [hl], c
        inc     l
        ld      a, LOAD_
        ld      [hl+], a
        ld      a, 3
        ld      [hl+], a
        ld      a, c
        add     5
        ld      c, a
        dec     d
        jr      nz, .lot

.puff   ld      a, [wPuff]
        and     a
        jr      z, .wasps
        dec     a
        ld      [wPuff], a
        ld      e, a
        ld      a, 20           ; how far they've gone
        sub     e
        ld      e, a
        ld      a, [wScroll]
        ld      d, a
        ld      a, [wPuffX]
        sub     d
        add     4
        ld      c, a
        ld      a, [wPuffY]
        add     12
        ld      b, a
        sub     e
        ld      d, a
        ld      a, c
        sub     e
        call    Speck
        ld      a, c
        add     e
        call    Speck
        ld      a, b
        add     e
        ld      d, a
        ld      a, c
        sub     e
        call    Speck
        ld      a, c
        add     e
        call    Speck

.wasps  ld      a, [wMany]
        ld      de, wWasps
.wasp   push    af
        ld      b, a            ; which way it goes
        inc     de
        ld      a, [wScroll]
        ld      c, a
        ld      a, [de]
        sub     c
        ld      c, a
        inc     de
        bit     0, b
        ld      b, 1 | $10      ; (the colours, for either sort of console)
        jr      nz, .right
        ld      b, 1 | $10 | $20
.right  push    bc
        inc     de
        ld      a, [de]
        call    Bob
        ld      b, a
        dec     de
        ld      a, [de]
        add     b
        add     8
        inc     de
        inc     de
        pop     bc
        push    de
        ld      d, b
        ld      b, a
        ld      e, WASP
        ld      a, [wClock]
        and     2
        jr      z, .wing
        ld      e, WASP + 4
.wing   call    Big
        pop     de
        pop     af
        dec     a
        jr      nz, .wasp

        ; The sun, behind everything
        ld      a, [wSun]
        ld      c, a
        sub     66
        jr      nc, .half
        cpl
        inc     a
.half   srl     a
        srl     a
        add     18
        ld      b, a
        ld      a, c
        add     16
        ld      c, a
        ld      de, $8200 | SUN
        call    Big

; Puts the rest of the sprites out of sight.
HideRest:
        ld      a, l
        cp      160
        ret     nc
        ld      [hl], 0
        add     4
        ld      l, a
        jr      HideRest

; A bit of pollen, at A across and D down.
Speck:  ld      [hl], d
        inc     l
        ld      [hl+], a
        ld      a, PUFF
        ld      [hl+], a
        ld      a, 3
        ld      [hl+], a
        ret

; MARK: The best score

LoadBest:
        ld      a, $0A          ; its memory's only there when it's asked for
        ld      [$0000], a
        ld      hl, sMark
        ld      de, .mark
        ld      b, 4
.check  ld      a, [de]
        inc     de
        cp      [hl]
        jr      nz, .new
        inc     hl
        dec     b
        jr      nz, .check
        ld      a, [hl+]
        ld      [wBest], a
        ld      a, [hl]
        ld      [wBest + 1], a
        jr      .shut
.new    xor     a
        ld      [wBest + 1], a
        ld      a, $10          ; something to beat
        ld      [wBest], a
.shut   xor     a
        ld      [$0000], a
        ret
.mark   db      "BUZZ"

KeepBest:
        ld      a, [wBest]
        ld      b, a
        ld      a, [wScore]
        ld      c, a
        ld      a, b
        sub     c
        ld      a, [wScore + 1]
        ld      d, a
        ld      a, [wBest + 1]
        sbc     d
        ret     nc
        ld      a, c
        ld      [wBest], a
        ld      a, d
        ld      [wBest + 1], a
        ld      a, $0A
        ld      [$0000], a
        ld      hl, sMark
        ld      de, LoadBest.mark
        ld      b, 4
.mark   ld      a, [de]
        inc     de
        ld      [hl+], a
        dec     b
        jr      nz, .mark
        ld      a, c
        ld      [hl+], a
        ld      a, [wBest + 1]
        ld      [hl], a
        xor     a
        ld      [$0000], a
        ld      de, .new
        jp      Say
.new    db      "GAME OVER: NEW BEST!", 0

; MARK: What's heard

Pick:   db      0, 10, $36, $80, $C2, $00, $86
Pour:   db      0, 24, $17, $40, $F3, $80, $85
Whoosh: db      3, 14, 0, 0, $A2, $42, $80
Sting:  db      3, 24, 0, 0, $F4, $5B, $80

TitleSong:
        db      8, $DE
        dw      .tune, .under, .bass, .drum
        db      $02, $46, $8A, $CE, $FF, $EC, $A8, $64, $20, $00, $13, $57, $75, $31, $00, $00
.tune   db      $80, $B4
        db      79,2, 76,1, 77,1, 79,2, 84,2, 81,2, 77,1, 79,1, 81,4,  79,2, 76,1, 77,1, 79,2, 76,2, 74,2, 71,1, 72,1, 74,4
        db      79,2, 76,1, 77,1, 79,2, 84,2, 86,2, 84,1, 81,1, 79,4,  77,2, 74,1, 76,1, 77,1, 76,1, 74,2, 72,4, 0,4, $FF
.under  db      $40, $62
        db      0,2, 64,1, 0,1, 0,2, 64,1, 0,1, 0,2, 65,1, 0,1, 0,2, 65,1, 0,1, 0,2, 64,1, 0,1, 0,2, 64,1, 0,1, 0,2, 62,1, 0,1, 0,2, 62,1, 0,1
        db      $FF
.bass   db      $20, 0
        db      48,2, 55,2, 48,2, 55,2, 53,2, 57,2, 53,2, 57,2, 48,2, 55,2, 48,2, 55,2, 43,2, 50,2, 43,2, 47,2, $FF
.drum   db      $41, 0
        db      $46,2, $14,1, $14,1, $FF

GameSong:
        db      6, $DE
        dw      .tune, .under, .bass, .drum
        db      $02, $46, $8A, $CE, $FF, $EC, $A8, $64, $20, $00, $13, $57, $75, $31, $00, $00
; (It buzzes about in half steps, like somebody better known.)
.tune   db      $40, $92
        db      81,1, 80,1, 81,1, 83,1, 84,2, 81,2, 76,2, 81,2, 84,4,  83,1, 82,1, 83,1, 84,1, 86,2, 83,2, 80,2, 76,2, 83,4
        db      81,1, 80,1, 81,1, 83,1, 84,2, 88,2, 86,1, 85,1, 86,1, 84,1, 83,2, 81,2,  80,2, 83,2, 76,2, 80,2, 81,4, 0,4, $FF
.under  db      $80, $51
        db      0,2, 60,1, 60,1, 0,2, 60,1, 0,1, 0,2, 60,1, 60,1, 0,2, 60,1, 0,1, 0,2, 59,1, 59,1, 0,2, 59,1, 0,1, 0,2, 59,1, 59,1, 0,2, 59,1, 0,1, $FF
.bass   db      $20, 0
        db      45,2, 52,2, 45,2, 52,2, 45,2, 52,2, 45,2, 48,2, 40,2, 47,2, 40,2, 47,2, 40,2, 47,2, 44,2, 40,2, $FF
.drum   db      $31, 0
        db      $14,2, $14,1, $14,1, $46,2, $14,2, $FF

GladSong:
        db      7, $FF
        dw      .tune, .under, .bass, 0
        db      $02, $46, $8A, $CE, $FF, $EC, $A8, $64, $20, $00, $13, $57, $75, $31, $00, $00
.tune   db      $80, $C4, 72,1, 76,1, 79,1, 84,2, 79,1, 84,6, 0,60, $FF
.under  db      $80, $93, 64,1, 67,1, 72,1, 76,2, 72,1, 76,6, 0,60, $FF
.bass   db      $20, 0, 48,3, 43,3, 48,5, 0,61, $FF

SadSong:
        db      10, $FF
        dw      .tune, 0, .bass, 0
        db      $02, $46, $8A, $CE, $FF, $EC, $A8, $64, $20, $00, $13, $57, $75, $31, $00, $00
.tune   db      $80, $C5, 76,2, 75,2, 74,2, 69,6, 0,60, $FF
.bass   db      $20, 0, 45,2, 44,2, 43,2, 45,5, 0,61, $FF

        INCLUDE "lib/pollen.inc"
