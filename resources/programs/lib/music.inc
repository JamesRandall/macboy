; Music for all four channels, and noises over the top of it.
;
; A song:  db FRAMES A STEP, WHERE EACH IS HEARD (as rNR51)
;          dw a track for each of the four, or 0
;          then the wave channel's sixteen bytes
; A track: db TWO SETTINGS: a pulse's shape and envelope (as rNR11 and rNR12); how
;             loud the wave is (as rNR32), and 0; or the noise's envelope, and 0
;          db NOTE, STEPS, ... then $FF to go round again. Note 0 is a rest, and
;             69 the A above middle C. For the noise it's what rNR43 should be.
; A noise: db CHANNEL (0 to 3), HOW MANY FRAMES IT HAS IT FOR, then the channel's five registers.

        SECTION "Music's memory", WRAM0, ALIGN[6]
wTracks: ds 4 * 8               ; for each: where it begins, where it's got to, steps left, and its settings
wHeld:   ds 4                   ; how long each belongs to a noise
wSpeed:  db
wStep:   db                     ; and 0 when there's no music

        SECTION "Music", ROM0
; Starts the song at HL.
MusicStart::
        ld      a, $80
        ldh     [rNR52], a
        ld      a, $77
        ldh     [rNR50], a
        ld      a, [hl+]
        ld      [wSpeed], a
        ld      a, 1
        ld      [wStep], a
        ld      a, [hl+]
        ldh     [rNR51], a
        ld      de, wTracks
        ld      b, 4
.track  push    hl
        ld      a, [hl+]
        ld      h, [hl]
        ld      l, a
        ld      a, h
        and     a
        jr      nz, .some
        inc     e
        ld      [de], a         ; none
        ld      a, e
        add     7
        ld      e, a
        jr      .next
.some   ld      a, [hl+]
        ld      c, a
        ld      a, [hl+]
        push    af
        push    bc
        ld      a, l            ; where it begins, and has got to
        ld      [de], a
        inc     e
        ld      a, h
        ld      [de], a
        inc     e
        ld      a, l
        ld      [de], a
        inc     e
        ld      a, h
        ld      [de], a
        inc     e
        ld      a, 1
        ld      [de], a
        inc     e
        pop     bc
        ld      a, c
        ld      [de], a
        inc     e
        pop     af
        ld      [de], a
        inc     e
        inc     e
.next   pop     hl
        inc     hl
        inc     hl
        dec     b
        jr      nz, .track
        xor     a
        ldh     [rNR30], a      ; (it can only be written when it's off)
        ld      c, LOW(_AUD3WAVERAM)
        ld      b, 16
.wave   ld      a, [hl+]
        ldh     [c], a
        inc     c
        dec     b
        jr      nz, .wave
        ld      a, $80
        ldh     [rNR30], a
        ret

MusicStop::
        xor     a
        ld      [wStep], a
        ldh     [rNR12], a
        ldh     [rNR22], a
        ldh     [rNR30], a
        ldh     [rNR42], a
        ret

; Once a frame.
Music:: ld      hl, wHeld
        ld      b, 4
.held   ld      a, [hl]
        and     a
        jr      z, .free
        dec     [hl]
.free   inc     l
        dec     b
        jr      nz, .held
        ld      hl, wStep
        ld      a, [hl]
        and     a
        ret     z
        dec     [hl]
        ret     nz
        ld      a, [wSpeed]
        ld      [hl], a
        ld      hl, wTracks
        ld      c, 0
.each   push    hl
        inc     l
        ld      a, [hl+]
        and     a
        jr      z, .next
        inc     l
        inc     l
        dec     [hl]
        jr      nz, .next
        dec     l
        ld      a, [hl-]
        ld      d, a
        ld      e, [hl]
.read   ld      a, [de]
        cp      $FF
        jr      nz, .note
        dec     l               ; round again
        ld      a, [hl-]
        ld      d, a
        ld      a, [hl+]
        ld      e, a
        inc     l
        jr      .read
.note   ld      b, a
        inc     de
        ld      a, [de]
        inc     de
        push    af
        ld      a, e
        ld      [hl+], a
        ld      a, d
        ld      [hl+], a
        pop     af
        ld      [hl+], a
        ld      a, [hl+]
        ld      d, a
        ld      e, [hl]
        ld      a, LOW(wHeld)
        add     c
        ld      l, a
        ld      a, [hl]
        and     a
        jr      nz, .next
        push    bc
        call    PlayNote
        pop     bc
.next   pop     hl
        ld      a, l
        add     8
        ld      l, a
        inc     c
        ld      a, c
        cp      4
        jr      nz, .each
        ret

; Note B on channel C, set as D and E say.
PlayNote:
        ld      a, c
        cp      3
        jr      z, .noise
        cp      2
        jr      z, .wave
        and     a
        ld      c, LOW(rNR21)
        jr      nz, .pulse
        ldh     [rNR10], a
        ld      c, LOW(rNR11)
.pulse  ld      a, d
        ldh     [c], a
        inc     c
        ld      a, b
        and     a
        jr      z, .rest
        ld      a, e
        ldh     [c], a
        inc     c
.pitch  ld      a, b
        sub     36
        add     a
        add     LOW(Notes)
        ld      l, a
        ld      a, HIGH(Notes)
        adc     0
        ld      h, a
        ld      a, [hl+]
        ldh     [c], a
        inc     c
        ld      a, [hl]
        or      $80
        ldh     [c], a
        ret
.rest   ld      a, 8            ; (0 would turn it off with a click)
        ldh     [c], a
        inc     c
        inc     c
        ld      a, $80
        ldh     [c], a
        ret
.wave   ld      a, b
        and     a
        jr      z, .quiet
        ld      a, d
.quiet  ldh     [rNR32], a
        ret     z
        ld      a, b            ; the same number's an octave lower here
        add     12
        ld      b, a
        ld      c, LOW(rNR33)
        jr      .pitch
.noise  ld      a, b
        and     a
        ret     z
        ldh     [rNR43], a
        ld      a, d
        ldh     [rNR42], a
        ld      a, $80
        ldh     [rNR44], a
        ret
Notes:  notes   36, 73

; Makes the noise at HL.
Noise:: ld      a, [hl+]
        ld      c, a
        add     LOW(wHeld)
        ld      e, a
        ld      d, HIGH(wHeld)
        ld      a, [hl+]
        ld      [de], a
        ld      a, c            ; each has five registers
        add     a
        add     a
        add     c
        add     LOW(rNR10)
        ld      c, a
        ld      b, 5
.more   ld      a, [hl+]
        ldh     [c], a
        inc     c
        dec     b
        jr      nz, .more
        ret
