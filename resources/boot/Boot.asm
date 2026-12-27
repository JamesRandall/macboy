; MacBoy's own boot ROM, for those who'd like to see the console start.
; It writes a name a letter at a time, plays two notes, and gets out of the
; way. (A console's own looks for a logo in the cartridge. This doesn't.)
;
; COLOR says it's a Color's, and REG_A and REG_C are what a program looks at
; to see which console it's on.

        SECTION "Boot", ROM0[0]
        xor     a
        ld      sp, $FFFE
        ld      hl, $9FFF
.clear  ld      [hl-], a
        bit     7, h
        jr      nz, .clear

        ld      de, Letters
        ld      hl, $8010
.tiles  ld      a, [de]
        inc     de
        ld      [hl+], a
        ld      [hl+], a
        ld      a, l
        cp      $70
        jr      nz, .tiles

        ld      a, $80
        ldh     [rNR52], a
        ldh     [rNR11], a
        ld      a, $77
        ldh     [rNR50], a
        ld      a, $F3
        ldh     [rNR51], a
        ld      a, $FC
        ldh     [rBGP], a
IF COLOR
        call    Colours
ENDC
        ld      a, $91
        ldh     [rLCDC], a

        ld      hl, $9907
.letter ld      b, 7
        call    Wait
        ld      a, l
        sub     6
        ld      [hl+], a
        cp      6
        jr      nz, .letter

        ld      c, LOW(1750)
        call    Note
        ld      b, 7
        call    Wait
        ld      c, LOW(1899)
        call    Note
        ld      b, 70
        call    Wait
        jp      Leave

Note:   ld      a, $F3
        ldh     [rNR12], a
        ld      a, c
        ldh     [rNR13], a
        ld      a, $87
        ldh     [rNR14], a
        ret

; Until the picture's finished, b times.
Wait:   ldh     a, [rLY]
        cp      144
        jr      nz, Wait
.over   ldh     a, [rLY]
        cp      145
        jr      nz, .over
        dec     b
        jr      nz, Wait
        ret

Letters:
        db      $82, $C6, $EE, $FE, $D6, $C6, $C6, $00
        db      $38, $6C, $C6, $C6, $FE, $C6, $C6, $00
        db      $7C, $C6, $C0, $C0, $C0, $C6, $7C, $00
        db      $FC, $C6, $C6, $FC, $C6, $C6, $FC, $00
        db      $7C, $C6, $C6, $C6, $C6, $C6, $7C, $00
        db      $C6, $C6, $6C, $38, $38, $38, $38, $00

        SECTION "Leave", ROM0[$F6]
Leave:
IF COLOR
        call    Finish
ELSE
        ld      b, 0
        nop
ENDC
        ld      c, REG_C
        ld      a, REG_A
        ldh     [rBANK], a

IF COLOR
        SECTION "Colour", ROM0[$200]
; A program without colours of its own has been given some already.
Colours:
        ld      a, [$143]
        bit     7, a
        ret     z
        ld      hl, .these
        ld      c, LOW(rBCPD)
        ld      a, $80
        ldh     [rBCPS], a
        ld      b, 8
.each   ld      a, [hl+]
        ldh     [c], a
        dec     b
        jr      nz, .each
        ret
.these  rgb     $FFFFFF, $C8C0D8, $8060A0, $6A1B4D

; Then every colour's white, and the hardware's told if it's to be as it was.
Finish:
        ld      a, [$143]
        bit     7, a
        jr      z, .grey
        ld      a, $80
        ldh     [rBCPS], a
        ld      b, 32
.white  ld      a, $FF
        ldh     [rBCPD], a
        ld      a, $7F
        ldh     [rBCPD], a
        dec     b
        jr      nz, .white
        ld      a, [$143]
        ldh     [rKEY0], a
        ret
.grey   ld      a, 4
        ldh     [rKEY0], a
        ld      a, 1
        ldh     [rOPRI], a
        ld      b, 0
        ret
ENDC
