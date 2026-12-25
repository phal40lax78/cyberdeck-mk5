// What every screen shares: the fonts, the colours, small LVGL helpers, the
// model the screens draw from, and the list of alerts. Loop task only.
// Offsets are from the screen's centre; everything stays inside a circle of
// radius 225 (desk-device-spec 8.2).
#pragma once

#include <Arduino.h>
#include <lvgl.h>

#include "../link/snap.h"

extern "C" {
LV_FONT_DECLARE(font_text)    // Rajdhani Medium 24: rows, details, buttons
LV_FONT_DECLARE(font_title)   // SemiBold 32: titles
LV_FONT_DECLARE(font_digits)  // SemiBold 60: digits, colon, + - % and space only
}

namespace kit {

// the built-in skin's (spec 8.2); M3's packs will name their own
constexpr uint32_t kText = 0x5EF6FF;
constexpr uint32_t kPrimary = 0xF0B537;
constexpr uint32_t kRed = 0xF75049;
constexpr uint32_t kAmber = 0xF0B537;
constexpr uint32_t kDim = 0x9A95A3;
constexpr uint32_t kButton = 0x262633;  // a button's ground

// ---- the model

struct Model {
  bool linked;       // a session is up and the overlay runs: `snap` is good
  bool up;           // a session is up
  const cqlink::Snapshot* snap;  // never null; empty when not `linked`
  uint32_t seq;      // a new number with each snapshot
  bool haveTime;
  int64_t utcMs;     // now, 0 without the time
  int32_t tz;        // minutes east
  const cqlink::Cards* cards;  // never null; empty when not `linked`
  bool timed;        // the time is this session's, so an answer can be stamped
};

enum class AlertKind : uint8_t { Permit, Question, Ask, Reload, Note };
struct Alert {
  AlertKind kind;
  int index;     // into the cards, or the snapshot's reloads or notes; 0 for the ask
  uint32_t id;   // the same alert keeps it from snapshot to snapshot
  uint32_t rgb;
};
constexpr int kAlertMost =
    cqlink::kPermits + cqlink::kAsks + 1 + cqlink::kReloads + cqlink::kNotes;
// In the spec's order: the permits, the questions, the ask, the memory note,
// the reloads, the other notes. How many were written.
int alerts(const cqlink::Snapshot& snap, const cqlink::Cards& cards, Alert out[kAlertMost]);

uint32_t idOf(const char* text);  // never 0

// ---- text

// hh:mm of a UTC time in the PC's zone; "--:--" when `utcMs` is 0
void clockText(char* out, size_t cap, int64_t utcMs, int32_t tz);
// "now", "5 min", "3 h", "2 d"; "" when either is 0
void ageText(char* out, size_t cap, int64_t sinceMs, int64_t nowMs);
// a reset time: "14:30" today, "Fri 14:30" otherwise; "" when 0
void whenText(char* out, size_t cap, int64_t atMs, int64_t nowMs, int32_t tz);

// ---- LVGL

lv_obj_t* screen();                 // black, no border, no padding, no scroll
lv_obj_t* bare(lv_obj_t* parent);   // no style, no clicks, no scroll
// A centred label `width` wide whose middle is `dy` below the centre. With
// `lines` above 0 it is that many lines high and cut with dots.
lv_obj_t* label(lv_obj_t* parent, const lv_font_t* font, uint32_t rgb, int dy, int width, int lines = 0);
void put(lv_obj_t* label, const char* text);  // only on a change: setting redraws
void show(lv_obj_t* o, bool shown);           // only on a change
// A pill button; its label is returned (its parent is the button). `cb` gets
// LV_EVENT_CLICKED with `user`; it starts with `if (!kit::tapped()) return;`.
lv_obj_t* button(lv_obj_t* parent, const char* name, int dx, int dy, int w, int h, lv_event_cb_t cb,
                 void* user = nullptr);
// The touch that has just ended was a tap, not a swipe across the button.
bool tapped();

}  // namespace kit
