#include "loading.h"

#include <Arduino.h>
#include <lvgl.h>
#include <math.h>

#include "kit.h"
#include "pen.h"

namespace loading {

namespace {

constexpr int kMid = 233;
// the PC's proportions off the bar's width: the ring 0.29 of it, the gap 0.06, the bar 1/19
constexpr int kBarW = 240, kBarH = 13, kGap = 14, kRing = 35;
constexpr int kBarX = kMid - kBarW / 2, kBarY = kMid + 34, kRingY = kBarY - kGap - kRing;
constexpr uint32_t kHoldMs = 700, kDotMs = 250;
constexpr uint32_t kGround = 0x0E0E17;

lv_obj_t* g_scr = nullptr;
int g_percent = 0;

void arc(lv_layer_t* l, float r, int w, float from, float to) {
  lv_draw_arc_dsc_t d;
  lv_draw_arc_dsc_init(&d);
  d.center = {kMid, kRingY};
  d.radius = lroundf(r);
  d.width = w;
  d.start_angle = fmodf(from, 360);
  d.end_angle = to - from >= 360 ? 360 : fmodf(to, 360);
  d.color = lv_color_hex(pen::kFrame);
  lv_draw_arc(l, &d);
}

void rect(lv_layer_t* l, int x, int y, int w, int h, bool filled) {
  lv_draw_rect_dsc_t d;
  lv_draw_rect_dsc_init(&d);
  d.bg_color = d.border_color = lv_color_hex(pen::kFrame);
  d.bg_opa = filled ? LV_OPA_COVER : LV_OPA_TRANSP;
  d.border_width = filled ? 0 : 1;
  const lv_area_t a = {x, y, x + w - 1, y + h - 1};
  lv_draw_rect(l, &d, &a);
}

void onDraw(lv_event_t* e) {
  lv_layer_t* l = lv_event_get_layer(e);
  arc(l, kRing, 3, 0, 360);
  // two C halves, the end of each drawn out to a tip; they turn as the start goes on
  constexpr float ro = kRing * .8f, ri = kRing * .36f;
  const float turn = g_percent * 3.6f;
  const auto at = [](float r, float deg) {
    const float a = deg * static_cast<float>(M_PI) / 180;
    return lv_point_precise_t{static_cast<lv_value_precise_t>(kMid + r * cosf(a)),
                              static_cast<lv_value_precise_t>(kRingY + r * sinf(a))};
  };
  for (const float half : {0.0f, 180.0f}) {
    const float from = turn + half + 8, to = turn + half + 172;
    arc(l, ro, lroundf(ro - ri), from, to);
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.p[0] = at(ro, to);
    t.p[1] = at((ro + ri) / 2, to + 10);
    t.p[2] = at(ri, to);
    t.color = lv_color_hex(pen::kFrame);
    lv_draw_triangle(l, &t);
  }
  arc(l, kRing * .2f, 2, 0, 360);
  rect(l, kBarX, kBarY, kBarW, kBarH, false);
  if (const int w = (kBarW - 6) * g_percent / 100; w > 0) rect(l, kBarX + 3, kBarY + 3, w, kBarH - 6, true);
}

}  // namespace

void step(int percent) {
  g_percent = constrain(percent, 0, 100);
  if (!g_scr) {
    g_scr = kit::screen();
    lv_obj_add_event_cb(g_scr, onDraw, LV_EVENT_DRAW_MAIN_END, nullptr);
    lv_screen_load(g_scr);
  }
  lv_obj_invalidate(g_scr);
  lv_refr_now(nullptr);
}

void chip(bool still) {
  if (!g_scr) return;
  lv_obj_remove_event_cb(g_scr, onDraw);
  constexpr const char* kWord = "BREACHING...";
  constexpr int kTrack = 3, kPad = 20, kHigh = 52;
  lv_obj_t* box = kit::bare(g_scr);
  lv_obj_t* text = lv_label_create(box);
  lv_obj_set_style_text_font(text, &font_big, 0);
  lv_obj_set_style_text_letter_space(text, kTrack, 0);
  lv_obj_set_style_text_color(text, lv_color_hex(pen::kCyan), 0);
  // as wide as all three dots: the word stands still while they count
  lv_obj_set_size(box, pen::width(&font_big, kWord) + 12 * kTrack + 2 * kPad, kHigh);
  lv_obj_set_style_bg_color(box, lv_color_hex(kGround), 0);
  lv_obj_set_style_bg_opa(box, LV_OPA_COVER, 0);
  lv_obj_set_style_border_color(box, lv_color_hex(pen::kFrame), 0);
  lv_obj_set_style_border_width(box, 2, 0);
  lv_obj_center(box);
  lv_label_set_text(text, kWord);
  lv_obj_align(text, LV_ALIGN_LEFT_MID, kPad, 0);
  lv_obj_invalidate(g_scr);
  for (uint32_t t = 0; t < kHoldMs; t += kDotMs) {
    if (!still) lv_label_set_text_fmt(text, "BREACHING%.*s", static_cast<int>(1 + t / kDotMs), "...");
    lv_refr_now(nullptr);
    delay(min(kDotMs, kHoldMs - t));
  }
}

}  // namespace loading
