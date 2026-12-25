#include "kit.h"

#include <string.h>
#include <time.h>

#include "../m0/ui.h"

namespace kit {

namespace {

constexpr int64_t kDayMs = 86400000;
const char* const kDays[] = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};

// the PC's wall clock as if it were UTC: the C library's zone is never asked
int64_t localMs(int64_t utcMs, int32_t tz) { return utcMs + tz * 60000LL; }

tm partsOf(int64_t local) {
  const time_t s = static_cast<time_t>(local / 1000);
  tm out{};
  gmtime_r(&s, &out);
  return out;
}

bool ofMemory(const cqlink::Note& n) { return !strcmp(n.word, "MEMORY") || !strcmp(n.word, "LEAK"); }

}  // namespace

// ---- the model

uint32_t idOf(const char* text) {
  uint32_t h = 2166136261u;  // FNV-1a
  for (; *text; text++) h = (h ^ static_cast<uint8_t>(*text)) * 16777619u;
  return h ? h : 1;
}

int alerts(const cqlink::Snapshot& snap, const cqlink::Cards& cards, Alert out[kAlertMost]) {
  int n = 0;
  // the kind's letter keeps a note from taking a reload's id
  auto add = [&](AlertKind kind, int index, uint32_t rgb, char letter, const char* name) {
    char full[sizeof(cqlink::Note::text) + 3];
    snprintf(full, sizeof(full), "%c:%s", letter, name);
    out[n++] = {kind, index, idOf(full), rgb};
  };
  for (int i = 0; i < cards.permitCount; i++) add(AlertKind::Permit, i, kPrimary, 'p', cards.permit[i].rid);
  for (int i = 0; i < cards.askCount; i++) add(AlertKind::Question, i, kPrimary, 'q', cards.ask[i].rid);
  if (snap.hasAsk) {
    char id[12];
    snprintf(id, sizeof(id), "%lu", static_cast<unsigned long>(snap.ask.id));
    add(AlertKind::Ask, 0, kRed, 'a', id);
  }
  auto notes = [&](bool memory) {
    for (int i = 0; i < snap.noteCount; i++) {
      const cqlink::Note& t = snap.notes[i];
      if (ofMemory(t) == memory) add(AlertKind::Note, i, strcmp(t.tone, "error") ? kText : kRed, 'n', t.word);
    }
  };
  notes(true);
  for (int i = 0; i < snap.reloadCount; i++) add(AlertKind::Reload, i, kPrimary, 'r', snap.reloads[i].key);
  notes(false);
  return n;
}

// ---- text

void clockText(char* out, size_t cap, int64_t utcMs, int32_t tz) {
  if (!utcMs) {
    strlcpy(out, "--:--", cap);
    return;
  }
  const int minutes = static_cast<int>(localMs(utcMs, tz) / 60000 % 1440);
  snprintf(out, cap, "%02d:%02d", minutes / 60, minutes % 60);
}

void ageText(char* out, size_t cap, int64_t sinceMs, int64_t nowMs) {
  if (!sinceMs || !nowMs) {
    strlcpy(out, "", cap);
    return;
  }
  const long min = static_cast<long>((nowMs - sinceMs) / 60000);
  if (min < 1) strlcpy(out, "now", cap);
  else if (min < 60) snprintf(out, cap, "%ld min", min);
  else if (min < 1440) snprintf(out, cap, "%ld h", min / 60);
  else snprintf(out, cap, "%ld d", min / 1440);
}

void whenText(char* out, size_t cap, int64_t atMs, int64_t nowMs, int32_t tz) {
  if (!atMs) {
    strlcpy(out, "", cap);
    return;
  }
  char hm[8];
  clockText(hm, sizeof(hm), atMs, tz);
  const int64_t at = localMs(atMs, tz);
  if (nowMs && at / kDayMs == localMs(nowMs, tz) / kDayMs) strlcpy(out, hm, cap);
  else snprintf(out, cap, "%s %s", kDays[partsOf(at).tm_wday], hm);
}

// ---- LVGL

lv_obj_t* screen() {
  lv_obj_t* s = lv_obj_create(nullptr);
  lv_obj_remove_style_all(s);
  lv_obj_set_scrollable(s, false);
  lv_obj_set_style_bg_color(s, lv_color_black(), 0);
  lv_obj_set_style_bg_opa(s, LV_OPA_COVER, 0);
  return s;
}

lv_obj_t* bare(lv_obj_t* parent) {
  lv_obj_t* o = lv_obj_create(parent);
  lv_obj_remove_style_all(o);
  lv_obj_set_clickable(o, false);
  lv_obj_set_scrollable(o, false);
  return o;
}

lv_obj_t* label(lv_obj_t* parent, const lv_font_t* font, uint32_t rgb, int dy, int width, int lines) {
  lv_obj_t* l = lv_label_create(parent);
  lv_obj_set_width(l, width);
  if (lines > 0) {
    lv_obj_set_height(l, lines * lv_font_get_line_height(font));
    lv_label_set_long_mode(l, LV_LABEL_LONG_MODE_DOTS);
  }
  lv_obj_set_style_text_font(l, font, 0);
  lv_obj_set_style_text_color(l, lv_color_hex(rgb), 0);
  lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
  lv_obj_align(l, LV_ALIGN_CENTER, 0, dy);
  lv_label_set_text(l, "");
  return l;
}

void put(lv_obj_t* label, const char* text) {
  // A label cut with dots holds the dots in its own text, so what was asked
  // for is remembered by its hash instead.
  if (lv_label_get_long_mode(label) == LV_LABEL_LONG_MODE_DOTS) {
    void* const hash = reinterpret_cast<void*>(static_cast<uintptr_t>(idOf(text)));
    if (lv_obj_get_user_data(label) == hash) return;
    lv_obj_set_user_data(label, hash);
  } else if (!strcmp(lv_label_get_text(label), text)) {
    return;
  }
  lv_label_set_text(label, text);
}

void show(lv_obj_t* o, bool shown) {
  if (lv_obj_is_hidden(o) == shown) lv_obj_set_hidden(o, !shown);
}

lv_obj_t* button(lv_obj_t* parent, const char* name, int dx, int dy, int w, int h, lv_event_cb_t cb, void* user) {
  lv_obj_t* b = lv_button_create(parent);
  lv_obj_set_size(b, w, h);
  lv_obj_align(b, LV_ALIGN_CENTER, dx, dy);
  lv_obj_set_style_radius(b, h / 2, 0);
  lv_obj_set_style_bg_color(b, lv_color_hex(kButton), 0);
  lv_obj_set_style_shadow_width(b, 0, 0);
  lv_obj_add_event_cb(b, cb, LV_EVENT_CLICKED, user);
  lv_obj_t* l = lv_label_create(b);
  lv_obj_set_style_text_font(l, &font_text, 0);
  lv_obj_set_style_text_color(l, lv_color_hex(kText), 0);
  lv_label_set_text(l, name);
  lv_obj_center(l);
  return l;
}

bool tapped() {
  constexpr float kSlop = 10;  // less than this is a tap
  const ui::Touch& t = ui::touch();
  const float dx = t.x - t.x0, dy = t.y - t.y0;
  return dx * dx + dy * dy < kSlop * kSlop;
}

}  // namespace kit
