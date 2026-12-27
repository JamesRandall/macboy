// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// A console with a cartridge in, its debugger and rewind. Use it from one thread at a time.
typedef struct BoySession BoySession;

#define BOY_SOUND_RATE 48000
#define BOY_THUMB_WIDTH 80
#define BOY_THUMB_HEIGHT 72

/// From JSON: {"path": a ROM or a program's source}, and if they're wanted "model": "auto", "dmg", "pocket", "super" or "color",
/// "boots": files with consoles' own boot ROMs, "opening": whether to see the console start, "time": what a cartridge's clock says,
/// in seconds since 1970 where the user is, "scheme": the colours a grey game has on a Color, "shades": what the four greys look like,
/// lightest first, "border": whether to show a Super Game Boy's, and "printer": whether there's one on the cable.
/// NULL if it can't, with why in `error` (free it with boy_string_free).
BoySession *boy_new(const char *description, char **error);
void boy_free(BoySession *s);
void boy_string_free(char *s);
void boy_bytes_free(uint8_t *p, size_t length);

/// Runs for at most `clocks`: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t boy_run(BoySession *s, uint64_t clocks);
uint64_t boy_now(const BoySession *s);
/// Its clocks, a second.
double boy_hz(const BoySession *s);
double boy_refresh_rate(const BoySession *s);
/// Whether the program's gone wrong: there's no instruction where it is.
bool boy_crashed(const BoySession *s);
/// The last whole frame, RGBA, until it next runs: 160 x 144, or 256 x 224 with a border.
const uint32_t *boy_frame(const BoySession *s, uint32_t *width, uint32_t *height, uint64_t *number);
/// Video memory as a picture, RGBA: "tiles", "map", "sprites", "sprite", "palette", "paper" or "screen". Free it with boy_bytes_free. NULL if there isn't one.
uint8_t *boy_picture(const BoySession *s, const char *what, const char *arguments, uint32_t *width, uint32_t *height, size_t *length);
/// Takes the sound made since last time: BOY_SOUND_RATE a second, left and right. Says how many numbers.
size_t boy_audio(BoySession *s, int16_t *out, size_t max);

/// The buttons that are down, a bit each: A, B, SELECT, START, right, left, up, down; then the second player's, which only a Super Game Boy has.
void boy_input(BoySession *s, uint16_t buttons);
/// Which way up it's held, for a cartridge that can tell: 16384 is on its side.
void boy_tilt(BoySession *s, int16_t x, int16_t y);
/// How much of the time from `since` until now the cartridge's motor's been on, from 0 to 1.
double boy_shaking(BoySession *s, uint64_t since);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *boy_command(BoySession *s, const char *name, const char *arguments);
void boy_peek(const BoySession *s, uint32_t address, uint8_t *out, size_t length);
bool boy_poke(BoySession *s, uint32_t address, const uint8_t *data, size_t length);

/// Free it with boy_bytes_free.
uint8_t *boy_save_state(BoySession *s, size_t *length);
/// NULL if it worked, or why it didn't.
char *boy_load_state(BoySession *s, const uint8_t *data, size_t length);

/// What the cartridge keeps, clock and all: nothing if it hasn't a battery. Free it with boy_bytes_free.
uint8_t *boy_ram(BoySession *s, size_t *length);
bool boy_load_ram(BoySession *s, const uint8_t *data, size_t length);

/// A small picture of a moment there is to go back to, and when it was.
uint64_t boy_thumbnail(const BoySession *s, size_t index, uint32_t *out);
