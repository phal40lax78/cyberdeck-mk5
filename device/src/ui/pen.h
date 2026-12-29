// What the pages draw with (desk-device-spec 8.2), on a flat layer of glass.h.
// Angles are degrees clockwise from 12 o'clock about the glass's centre; a
// text's y is its baseline. Colours are 0xRRGGBB, `o` is 0 (nothing) to 255.
#pragma once

#include <Arduino.h>
#include <lvgl.h>

// Korean: font_s, m, row, l, title, quest and done fall back to IBM Plex Sans KR (font_ko14, 17, 20, 28).
extern "C" {
LV_FONT_DECLARE(font_xs)     // Bold 13: the small gauge's and the alerts' figures
LV_FONT_DECLARE(font_s)      // Rajdhani SemiBold 16: times, the keys' names
LV_FONT_DECLARE(font_m)      // SemiBold 19: talk, the card's title, an alert's words
LV_FONT_DECLARE(font_l)      // SemiBold 23: titles
LV_FONT_DECLARE(font_clock)  // Bold 21: the chats' clocks, a gauge's figures
LV_FONT_DECLARE(font_big)    // Bold 28: headings
LV_FONT_DECLARE(font_quest)  // Medium 32 and 36: a banner's title
LV_FONT_DECLARE(font_done)
LV_FONT_DECLARE(font_head)   // SemiBold 10, Medium 6: a banner's header and the transfer's, only the letters they have
LV_FONT_DECLARE(font_nums)
LV_FONT_DECLARE(font_row)    // Barlow Semi Condensed Medium 20: a reply, for the PC's Bahnschrift
}

namespace pen {

// Character view's colours (native/overlay/src/look.rs)
constexpr uint32_t kCyan = 0x5EF6FF, kYellow = 0xFFF850, kRed = 0xFF5D54, kGreen = 0x64FFB9;
constexpr uint32_t kClock = 0xF0505E, kFrame = 0xF75049, kPlate = 0xFCE454, kInk = 0x12060A, kFaint = 0x8A5C61,
                   kName = 0xFF7067;

struct Pt {
  float x, y;
};
constexpr Pt kMid = {233, 233};  // the glass's centre
Pt at(float r, float deg, Pt mid = kMid);

// Is any of this part being redrawn? Ask before drawing anything dear.
bool touches(const lv_layer_t* l, const lv_area_t& a);
// To be called with the place of whatever LVGL itself is given to draw: see glass::drawn()
void told(const lv_layer_t* l, const lv_area_t& a);
// Draw only inside `a` from here on; the caller puts l->_clip_area back. False:
// nothing of it is being redrawn.
bool narrow(lv_layer_t* l, const lv_area_t& a);
inline lv_area_t area(float x, float y, float w, float h) {
  return {static_cast<int32_t>(x) - 1, static_cast<int32_t>(y) - 1, static_cast<int32_t>(x + w) + 1,
          static_cast<int32_t>(y + h) + 1};
}

void fill(lv_layer_t* l, float x, float y, float w, float h, uint32_t rgb, uint8_t o = 255);
// A see-through box with a soft edge: `o` from its outermost step to its inside, `step` pixels each.
constexpr int kSoft = 5;
void soft(lv_layer_t* l, float x, float y, float w, float h, float step, uint32_t rgb, const uint8_t (&o)[kSoft]);
void poly(lv_layer_t* l, const Pt* p, int n, uint32_t rgb, uint8_t o = 255);  // convex, up to 20 points
void line(lv_layer_t* l, Pt a, Pt b, float w, uint32_t rgb, uint8_t o = 255);
void loop(lv_layer_t* l, const Pt* p, int n, float w, uint32_t rgb, uint8_t o = 255);  // a closed outline
// A box whose corners are cut: `tl` and so on are the cuts, 0 for a square one.
// Writes up to 8 points for poly() and loop(); how many.
int cut(Pt out[8], float x, float y, float w, float h, float tl, float tr, float br, float bl);
// `r` is the outer radius, whole pixels as LVGL draws it; from `d0` clockwise to `d1`.
void arc(lv_layer_t* l, int r, int w, float d0, float d1, uint32_t rgb, uint8_t o = 255);
// The same with ends at any part of a degree, for at most half a circle: LVGL's own
// arc drops the fractions, which left the gauge's pips uneven. `soft` is how many
// pixels its edges fade over; `mid` the circle's centre.
void sector(lv_layer_t* l, int r, int w, float d0, float d1, uint32_t rgb, uint8_t o = 255, float soft = 1,
            Pt mid = kMid);
void disc(lv_layer_t* l, float x, float y, float r, uint32_t rgb, uint8_t o = 255);

enum class Al : uint8_t { Left, Mid, Right };
int width(const lv_font_t* f, const char* s);
// One line, never wrapped.
void text(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, Al al = Al::Left,
          uint8_t o = 255);
// What goes under a text() to lift it off the ground: its letters eight times, a pixel
// off to each side, each `o` strong.
void halo(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, uint8_t o);
// text() over its drop shadow, as shadowed() in native/overlay/src/hud.rs has it.
void said(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, Al al = Al::Left,
          uint8_t o = 255);
// Letters along a circle about `mid`, their feet on radius `r`, from `deg` clockwise (Left),
// about it (Mid) or up to it (Right).
void around(lv_layer_t* l, const char* s, const lv_font_t* f, float r, float deg, uint32_t rgb, Al al = Al::Left,
            uint8_t o = 255, Pt mid = kMid);

// Breaks a text at spaces, and inside a word that is too long, into lines no
// wider than `w`; the last of `most` lines ends in an ellipsis if more was left. Lines are
// written one after another into `out` as NUL ended strings, `starts` their
// offsets; how many.
int wrap(const lv_font_t* f, const char* s, int w, int most, char* out, size_t cap, uint16_t* starts);

// ---- Character view's marks

// A reply's row without its words (say() in native/overlay/src/hud.rs): the chosen
// one a yellow plate, its bottom right corner cut, for kInk; any other only a thin
// bar of `rgb` at its left.
void row(lv_layer_t* l, float x, float y, float w, float h, uint32_t rgb, bool lit);

enum class Sign : uint8_t { None, Need, Unread, Work, Done, Cut, Queue };
uint32_t ink(Sign s);
// A sign that has just changed, as the PC's blink() in native/overlay/src/card.rs
// has it: filled and lit, then an empty box, in turns; four dips; then as it is.
struct Blink {
  enum class Box : uint8_t { Rest, Full, Empty } box = Box::Rest;
  float bar = 0;  // how lit it and the bar behind it are, 0 to 1
  float o = 1;
  float ghost = 0;  // the empty box a queued one had, as it fades, 0 to 1
};
Blink blink(uint32_t t);  // `t` ms after the change
uint32_t look(const Blink& b);  // differs when it is to be drawn again
constexpr uint32_t kTeal = 0x19FFBE;  // the bar's
uint32_t lit(uint32_t rgb, const Blink& b);  // an ink, turned to the bar's as it lights
// The checkbox, `z` half its side. `query`: a '?' in it, a chat at work gone
// quiet (the PC's query_mark() in native/overlay/src/card.rs).
void sign(lv_layer_t* l, float x, float y, float z, Sign s, const Blink& b = {}, bool query = false);

// Where a chat is: a VS Code panel, a terminal, a queued run. About 18 by 14.
enum class Mark : uint8_t { None, Panel, Term, Run };
void mark(lv_layer_t* l, float x, float y, Mark m, uint32_t rgb);

// A choice's mark about (x, y): round for one of them, square for several; `on` it is
// filled with `rgb` and ticked in `tick`, else only outlined.
void pick(lv_layer_t* l, float x, float y, bool multi, bool on, uint32_t rgb, uint32_t tick);

// The tracker's crosshair, `w` wide, its right end and its middle.
void crosshair(lv_layer_t* l, float right, float y, float w, uint8_t o = 255);

// A key: a cyan disc of radius 17 with its icon, its name above it. `held` is
// how much of the 0.8 s ring is there, 0 to 1. `on` is how lit it is, 0 to 1.
enum class Key : uint8_t { Open, Read, Archive, Delete };
void key(lv_layer_t* l, float x, float y, Key k, const char* name, float on, float held = 0);

inline float ease(float k) {  // cubic, out
  k = 1 - constrain(k, 0.0f, 1.0f);
  return 1 - k * k * k;
}
inline float mix(float a, float b, float k) { return a + (b - a) * k; }

}  // namespace pen
