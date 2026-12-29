#include "ui.h"

#include <Arduino_GFX_Library.h>
#include <JPEGDEC.h>
#include <esp_heap_caps.h>
#include <esp_task_wdt.h>
#include <lvgl.h>
#include <math.h>
#include <mbedtls/base64.h>
#include <string.h>

#include "board_175c.h"
#include "frame_jpg.h"  // M0_FRAME_JPG, M0_FRAME_JPG_LEN (tools/jpg_to_header.py)
#include "hw.h"

// The flush callback hands the vendor GFX a tightly packed block. That only
// holds when LVGL packs each row with no padding (spec 10.1).
static_assert(LV_DRAW_BUF_STRIDE_ALIGN == 1, "lv_conf.h must keep LV_DRAW_BUF_STRIDE_ALIGN at 1");

// Byte order, unverified, M0 checks. Default: LVGL draws native RGB565 and the
// GFX library puts each pixel on the wire high byte first by itself
// (Arduino_ESP32QSPI::writePixels). With -DM0_LVGL_SWAPPED=1 LVGL swaps the
// bytes itself and the "Be" GFX call is used instead. If the screen shows the
// wrong colours (red and blue swapped, or green speckle), flip this option.
#if defined(M0_LVGL_SWAPPED) && M0_LVGL_SWAPPED
static constexpr lv_color_format_t kFormat = LV_COLOR_FORMAT_RGB565_SWAPPED;
#else
static constexpr lv_color_format_t kFormat = LV_COLOR_FORMAT_RGB565;
#endif

namespace {

constexpr int kW = board::LCD_WIDTH;
constexpr int kH = board::LCD_HEIGHT;
constexpr float kCx = (kW - 1) / 2.0f;  // 232.5
constexpr float kCy = (kH - 1) / 2.0f;

// The two draw buffers: internal RAM that DMA can read. Allocated first.
uint8_t* g_buf1 = nullptr;
uint8_t* g_buf2 = nullptr;

lv_display_t* g_disp = nullptr;
lv_obj_t* g_radiusScr = nullptr;
lv_obj_t* g_fillScr = nullptr;
lv_obj_t* g_fillRect = nullptr;
lv_obj_t* g_readout = nullptr;
lv_obj_t* g_dot = nullptr;

// What the flush callback has done since the last reset.
struct FlushStats {
  uint32_t count = 0;
  uint32_t pixels = 0;
  uint32_t us = 0;      // time inside the GFX draw call
  uint32_t maxUs = 0;
  uint32_t odd = 0;     // areas that were not even in x, y, width and height
};
FlushStats g_flush;

// what ui::touch() gives: only the touches LVGL sees too
ui::Touch g_touch{};

// The last touch, for the readout.
volatile bool g_down = false;
int16_t g_tx = 0, g_ty = 0;
float g_maxDist = 0;

// The panel is off (ui::setDark), and the touch that woke it is still down.
bool g_dark = false;
bool g_wakeTouch = false;

#if CHATQ_DEV
uint16_t* g_shot = nullptr;  // set while ui::shot collects a frame
constexpr uint32_t kTapMs = 120;
constexpr uint32_t kPressMs = 1500;
constexpr uint32_t kDragMs = 300;
constexpr uint32_t kDragStillMs = 60;  // at the end, so that lifting throws no list
// The injected finger: from (x1, y1) to (x2, y2) over `moveMs`, then still until
// `ms`. A tap is one that does not move.
struct Finger {
  int16_t x1, y1, x2, y2;
  uint32_t moveMs, ms;  // ms 0: none
  uint32_t at;          // when `begun`
  bool begun;           // the clock starts at the first read, so that one is at (x1, y1)
};
Finger g_finger{};
#endif

void flushCb(lv_display_t* d, const lv_area_t* a, uint8_t* px) {
  const int32_t w = lv_area_get_width(a);
  const int32_t h = lv_area_get_height(a);
  // The panel wants even windows. The invalidate hook makes the invalidated
  // area even, and LVGL 9.6.1 get_max_row (lv_refr.c) sends the same event
  // for each candidate strip height, so strips come out even too. This count
  // is the check that it holds on the device: it should read 0.
  if ((a->x1 & 1) || (a->y1 & 1) || (w & 1) || (h & 1)) g_flush.odd++;

#if CHATQ_DEV
  if (g_shot) {
    const uint16_t* row = reinterpret_cast<const uint16_t*>(px);
    for (int32_t y = a->y1; y <= a->y2; y++, row += w) memcpy(g_shot + y * kW + a->x1, row, w * 2);
  }
#endif

  if (g_dark) {  // a sleeping panel is not written; waking redraws it all
    lv_display_flush_ready(d);
    return;
  }

  const uint32_t t0 = micros();
#if defined(M0_LVGL_SWAPPED) && M0_LVGL_SWAPPED
  hw::gfx->draw16bitBeRGBBitmap(a->x1, a->y1, reinterpret_cast<uint16_t*>(px), w, h);
#else
  hw::gfx->draw16bitRGBBitmap(a->x1, a->y1, reinterpret_cast<uint16_t*>(px), w, h);
#endif
  const uint32_t dt = micros() - t0;

  g_flush.count++;
  g_flush.pixels += static_cast<uint32_t>(w) * h;
  g_flush.us += dt;
  if (dt > g_flush.maxUs) g_flush.maxUs = dt;
  lv_display_flush_ready(d);
}

// Make every invalidated area start on an even x and y and end on an odd x
// and y: even width and height, at least 2 lines. The CO5300 needs this.
void invalidateCb(lv_event_t* e) {
  lv_area_t* a = lv_event_get_invalidated_area(e);
  a->x1 &= ~1;
  a->y1 &= ~1;
  a->x2 |= 1;
  a->y2 |= 1;
  if (a->x2 > kW - 1) a->x2 = kW - 1;
  if (a->y2 > kH - 1) a->y2 = kH - 1;
}

void touchCb(lv_indev_t*, lv_indev_data_t* data) {
  int16_t x = 0, y = 0;
  uint32_t at = 0;
  bool down = hw::touchRead(x, y, at);
#if CHATQ_DEV
  if (!down && g_finger.ms) {
    const uint32_t now = millis();
    if (!g_finger.begun) {
      g_finger.begun = true;
      g_finger.at = now;
    }
    at = g_finger.at;
    const uint32_t t = now - g_finger.at;
    if (t < g_finger.ms) {
      down = true;
      const float k = t < g_finger.moveMs ? static_cast<float>(t) / g_finger.moveMs : 1.0f;
      x = g_finger.x1 + lroundf((g_finger.x2 - g_finger.x1) * k);
      y = g_finger.y1 + lroundf((g_finger.y2 - g_finger.y1) * k);
    } else {
      g_finger.ms = 0;
    }
  }
#endif
  if (down) {
    g_tx = x;
    g_ty = y;
  }
  // a tap on a dark screen only wakes it: LVGL never sees that press
  if (down && g_dark && !g_down) {
    ui::setDark(false);
    g_wakeTouch = true;
  }
  if (!down) g_wakeTouch = false;
  const bool seen = down && !g_wakeTouch;
  if (seen) {
    if (!g_touch.down) {
      g_touch.count++;
      g_touch.x0 = x;
      g_touch.y0 = y;
      g_touch.at = at;
    }
    g_touch.x = x;
    g_touch.y = y;
    g_touch.two = hw::touchTwo();
  }
  g_touch.down = seen;
  data->point.x = g_tx;
  data->point.y = g_ty;
  data->state = seen ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
  g_down = down;
}

uint32_t tickCb() { return millis(); }

void logCb(lv_log_level_t, const char* msg) {
  Serial.print("[lvgl] ");
  Serial.println(msg);
}

void resetFlush() { g_flush = FlushStats(); }

void printFlush(const char* what, uint32_t totalUs) {
  Serial.printf("%s: %.2f ms, %u flushes, %u px, gfx %.2f ms (worst %.2f), odd areas %u\n", what,
                totalUs / 1000.0f, static_cast<unsigned>(g_flush.count),
                static_cast<unsigned>(g_flush.pixels), g_flush.us / 1000.0f, g_flush.maxUs / 1000.0f,
                static_cast<unsigned>(g_flush.odd));
}

// A plain object with no border, padding, scrolling or clicks.
lv_obj_t* bareObj(lv_obj_t* parent) {
  lv_obj_t* o = lv_obj_create(parent);
  lv_obj_remove_style_all(o);
  lv_obj_set_clickable(o, false);
  lv_obj_set_scrollable(o, false);
  return o;
}

lv_obj_t* blackScreen() {
  lv_obj_t* s = lv_obj_create(nullptr);
  lv_obj_set_scrollable(s, false);
  lv_obj_set_style_bg_color(s, lv_color_black(), 0);
  lv_obj_set_style_bg_opa(s, LV_OPA_COVER, 0);
  lv_obj_set_style_border_width(s, 0, 0);
  lv_obj_set_style_pad_all(s, 0, 0);
  return s;
}

void buildRadius() {
  g_radiusScr = blackScreen();

  // Circles every 4 px from r205 to r233. r233 is the panel's edge: a ring of
  // diameter 466 touches all four sides. The ones the glass clips show up as
  // missing arcs on the screen (T2-3).
  constexpr int kFirst = 205, kLast = 233, kStep = 4;
  int idx = 0;
  for (int r = kFirst; r <= kLast; r += kStep, idx++) {
    const lv_color_t col = (idx & 1) ? lv_color_hex(0xFFD000) : lv_color_hex(0xFFFFFF);
    lv_obj_t* ring = bareObj(g_radiusScr);
    lv_obj_set_size(ring, 2 * r, 2 * r);
    lv_obj_set_pos(ring, kW / 2 - r, kH / 2 - r);
    lv_obj_set_style_radius(ring, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_opa(ring, LV_OPA_TRANSP, 0);
    lv_obj_set_style_border_width(ring, 1, 0);
    lv_obj_set_style_border_color(ring, col, 0);
    lv_obj_set_style_border_opa(ring, LV_OPA_COVER, 0);

    // Label the ring where it crosses its own angle, so labels never overlap.
    const float ang = (idx * 45.0f + 20.0f) * 3.14159265f / 180.0f;
    const float lr = r - 13.0f;
    const int lx = static_cast<int>(kCx + lr * sinf(ang));
    const int ly = static_cast<int>(kCy - lr * cosf(ang));
    lv_obj_t* lab = lv_label_create(g_radiusScr);
    lv_label_set_text_fmt(lab, "%d", r);
    lv_obj_set_style_text_font(lab, &lv_font_montserrat_14, 0);
    lv_obj_set_style_text_color(lab, col, 0);
    lv_obj_set_style_bg_color(lab, lv_color_black(), 0);
    lv_obj_set_style_bg_opa(lab, LV_OPA_COVER, 0);
    lv_obj_set_pos(lab, lx - 12, ly - 8);
  }

  // Crosshair through the centre, 1 px, dark grey.
  lv_obj_t* hl = bareObj(g_radiusScr);
  lv_obj_set_size(hl, kW, 1);
  lv_obj_set_pos(hl, 0, kH / 2);
  lv_obj_set_style_bg_color(hl, lv_color_hex(0x404040), 0);
  lv_obj_set_style_bg_opa(hl, LV_OPA_COVER, 0);
  lv_obj_t* vl = bareObj(g_radiusScr);
  lv_obj_set_size(vl, 1, kH);
  lv_obj_set_pos(vl, kW / 2, 0);
  lv_obj_set_style_bg_color(vl, lv_color_hex(0x404040), 0);
  lv_obj_set_style_bg_opa(vl, LV_OPA_COVER, 0);

  // Touch readout in the middle.
  g_readout = lv_label_create(g_radiusScr);
  lv_obj_set_style_text_font(g_readout, &lv_font_montserrat_20, 0);
  lv_obj_set_style_text_color(g_readout, lv_color_hex(0x00FF80), 0);
  lv_obj_set_style_text_align(g_readout, LV_TEXT_ALIGN_CENTER, 0);
  lv_obj_set_style_bg_color(g_readout, lv_color_black(), 0);
  lv_obj_set_style_bg_opa(g_readout, LV_OPA_COVER, 0);
  lv_obj_set_width(g_readout, 170);
  lv_label_set_text(g_readout, "touch me");
  lv_obj_align(g_readout, LV_ALIGN_CENTER, 0, 0);

  // A dot that follows the finger.
  g_dot = bareObj(g_radiusScr);
  lv_obj_set_size(g_dot, 12, 12);
  lv_obj_set_style_radius(g_dot, LV_RADIUS_CIRCLE, 0);
  lv_obj_set_style_bg_color(g_dot, lv_color_hex(0xFF2020), 0);
  lv_obj_set_style_bg_opa(g_dot, LV_OPA_COVER, 0);
  lv_obj_set_hidden(g_dot, true);
}

// Alignment chart: a coloured bar at each edge, labelled, and a white ring at
// r 231. A picture that sits off the glass's centre shows as one bar shorter
// than the one opposite, or the ring cut on one side. Added 2026-12-22 after
// the user saw the fill test "offset" on the round glass and could not tell
// which way.
lv_obj_t* g_alignScr = nullptr;

void buildAlign() {
  g_alignScr = blackScreen();
  struct Bar {
    const char* name;
    uint32_t rgb;
    int x, y, w, h;
  };
  constexpr int kLen = 60, kThick = 24;
  const Bar bars[] = {
      {"TOP", 0xFF2020, kW / 2 - kThick / 2, 0, kThick, kLen},
      {"RIGHT", 0x20FF20, kW - kLen, kH / 2 - kThick / 2, kLen, kThick},
      {"BOTTOM", 0x2060FF, kW / 2 - kThick / 2, kH - kLen, kThick, kLen},
      {"LEFT", 0xFFD000, 0, kH / 2 - kThick / 2, kLen, kThick},
  };
  for (const Bar& b : bars) {
    lv_obj_t* o = bareObj(g_alignScr);
    lv_obj_set_pos(o, b.x, b.y);
    lv_obj_set_size(o, b.w, b.h);
    lv_obj_set_style_bg_color(o, lv_color_hex(b.rgb), 0);
    lv_obj_set_style_bg_opa(o, LV_OPA_COVER, 0);
  }
  const struct {
    const char* text;
    uint32_t rgb;
    int dx, dy;
  } labels[] = {{"TOP", 0xFF2020, 0, -120}, {"RIGHT", 0x20FF20, 120, 0},
                {"BOTTOM", 0x2060FF, 0, 120}, {"LEFT", 0xFFD000, -120, 0}};
  for (const auto& l : labels) {
    lv_obj_t* lab = lv_label_create(g_alignScr);
    lv_label_set_text(lab, l.text);
    lv_obj_set_style_text_font(lab, &lv_font_montserrat_20, 0);
    lv_obj_set_style_text_color(lab, lv_color_hex(l.rgb), 0);
    lv_obj_align(lab, LV_ALIGN_CENTER, l.dx, l.dy);
  }
  constexpr int kR = 231;
  lv_obj_t* ring = bareObj(g_alignScr);
  lv_obj_set_size(ring, 2 * kR, 2 * kR);
  lv_obj_set_pos(ring, kW / 2 - kR, kH / 2 - kR);
  lv_obj_set_style_radius(ring, LV_RADIUS_CIRCLE, 0);
  lv_obj_set_style_bg_opa(ring, LV_OPA_TRANSP, 0);
  lv_obj_set_style_border_width(ring, 2, 0);
  lv_obj_set_style_border_color(ring, lv_color_white(), 0);
  lv_obj_set_style_border_opa(ring, LV_OPA_COVER, 0);
}


void buildFill() {
  g_fillScr = blackScreen();
  g_fillRect = bareObj(g_fillScr);
  lv_obj_set_size(g_fillRect, 61, 41);  // odd size on purpose: the hook must round it
  lv_obj_set_style_bg_color(g_fillRect, lv_color_white(), 0);
  lv_obj_set_style_bg_opa(g_fillRect, LV_OPA_COVER, 0);
  lv_obj_set_hidden(g_fillRect, true);
}

// Refresh the readout, and print a line when a touch starts, ends or sets a
// new record distance from the centre. Rate limited.
void updateReadout() {
  static bool wasDown = false;
  static int16_t lastX = -1, lastY = -1;
  static uint32_t lastMs = 0;
  const uint32_t now = millis();
  if (lv_screen_active() != g_radiusScr) return;
  if (now - lastMs < 40) return;
  lastMs = now;

  const bool down = g_down;
  const int16_t x = g_tx, y = g_ty;
  const float dist = sqrtf((x - kCx) * (x - kCx) + (y - kCy) * (y - kCy));

  if (down && (!wasDown || x != lastX || y != lastY)) {
    if (!wasDown) g_maxDist = 0;
    if (dist > g_maxDist) g_maxDist = dist;
    lv_label_set_text_fmt(g_readout, "x %d  y %d\nr %d  max %d\nint %u", x, y, static_cast<int>(dist + 0.5f),
                          static_cast<int>(g_maxDist + 0.5f), static_cast<unsigned>(hw::touchIntCount()));
    lv_obj_set_pos(g_dot, x - 6, y - 6);
    lv_obj_set_hidden(g_dot, false);
    lastX = x;
    lastY = y;
  }
  if (down && !wasDown) Serial.printf("touch down x=%d y=%d r=%.1f\n", x, y, dist);
  if (!down && wasDown) {
    Serial.printf("touch up   x=%d y=%d r=%.1f (largest r this touch %.1f, INT edges %u)\n", lastX, lastY,
                  sqrtf((lastX - kCx) * (lastX - kCx) + (lastY - kCy) * (lastY - kCy)), g_maxDist,
                  static_cast<unsigned>(hw::touchIntCount()));
    lv_obj_set_hidden(g_dot, true);
  }
  wasDown = down;
}

// ---- JPEG ----------------------------------------------------------------

struct JpegTarget {
  uint16_t* px;
  int w, h;
};

// JPEGDEC hands over one MCU-row group at a time: iWidth x iHeight pixels, rows
// packed with stride iWidth, of which the first iWidthUsed columns count.
int jpegDraw(JPEGDRAW* p) {
  JpegTarget* t = static_cast<JpegTarget*>(p->pUser);
  int n = p->iWidthUsed;
  if (p->x + n > t->w) n = t->w - p->x;
  if (n <= 0) return 1;
  for (int r = 0; r < p->iHeight; r++) {
    const int y = p->y + r;
    if (y >= t->h) break;
    memcpy(t->px + static_cast<size_t>(y) * t->w + p->x, p->pPixels + static_cast<size_t>(r) * p->iWidth,
           static_cast<size_t>(n) * 2);
  }
  return 1;
}

JPEGDEC* g_jpeg = nullptr;

}  // namespace

namespace ui {

bool allocBuffers() {
  // Internal RAM, DMA capable, both before anything else can fragment it.
  g_buf1 = static_cast<uint8_t*>(heap_caps_malloc(board::DRAW_BUF_BYTES, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL));
  g_buf2 = static_cast<uint8_t*>(heap_caps_malloc(board::DRAW_BUF_BYTES, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL));
  return g_buf1 != nullptr && g_buf2 != nullptr;
}

bool init() {
  if (!g_buf1 || !g_buf2 || !hw::gfx) return false;

  lv_init();
  lv_log_register_print_cb(logCb);
  lv_tick_set_cb(tickCb);

  g_disp = lv_display_create(kW, kH);
  if (!g_disp) return false;
  lv_display_set_color_format(g_disp, kFormat);  // before set_buffers
  lv_display_set_buffers(g_disp, g_buf1, g_buf2, board::DRAW_BUF_BYTES, LV_DISPLAY_RENDER_MODE_PARTIAL);
  lv_display_set_flush_cb(g_disp, flushCb);
  lv_display_add_event_cb(g_disp, invalidateCb, LV_EVENT_INVALIDATE_AREA, nullptr);

  lv_indev_t* in = lv_indev_create();
  lv_indev_set_type(in, LV_INDEV_TYPE_POINTER);
  lv_indev_set_read_cb(in, touchCb);

  buildRadius();
  buildAlign();
  buildFill();
  return true;
}

void setDark(bool dark) {
  if (dark == g_dark) return;
  g_dark = dark;
  if (dark && g_down) {  // the finger on it now neither clicks nor wakes it
    g_wakeTouch = true;
    for (lv_indev_t* in = lv_indev_get_next(nullptr); in; in = lv_indev_get_next(in)) lv_indev_wait_release(in);
  }
  hw::screenOn(!dark);
  if (!dark && g_disp) lv_obj_invalidate(lv_screen_active());
}

bool dark() { return g_dark; }

const Touch& touch() { return g_touch; }
bool touching() { return g_down || hw::touchWaits(); }

uint16_t* drawBuffer(int i) { return reinterpret_cast<uint16_t*>(i ? g_buf2 : g_buf1); }

void showAlign() {
  lv_screen_load(g_alignScr);
  lv_obj_invalidate(g_alignScr);
  lv_refr_now(g_disp);
  Serial.println("align chart shown: bars 60 px long at each edge, white ring r 231");
}

void showRadius() {
  g_maxDist = 0;
  lv_screen_load(g_radiusScr);
  lv_obj_invalidate(g_radiusScr);
  resetFlush();
  const uint32_t t0 = micros();
  lv_refr_now(g_disp);
  printFlush("radius chart drawn", micros() - t0);
}

void runFill() {
  struct Step {
    const char* name;
    uint32_t rgb;
  };
  static const Step steps[] = {{"red", 0xFF0000}, {"green", 0x00FF00}, {"blue", 0x0000FF},
                               {"white", 0xFFFFFF}, {"black", 0x000000}};

  lv_obj_set_hidden(g_fillRect, true);
  lv_screen_load(g_fillScr);
  Serial.println("fill test: whole-screen colours");
  for (const Step& s : steps) {
    lv_obj_set_style_bg_color(g_fillScr, lv_color_hex(s.rgb), 0);
    lv_obj_invalidate(g_fillScr);
    resetFlush();
    const uint32_t t0 = micros();
    lv_refr_now(g_disp);
    char what[24];
    snprintf(what, sizeof(what), "  %s", s.name);
    printFlush(what, micros() - t0);
    pump(600);
  }

  // A 61x41 rectangle moving in odd steps over black: every move invalidates
  // an area that starts and ends on odd pixels, which the hook must round.
  Serial.println("fill test: moving partial rectangle (odd size, odd steps)");
  lv_obj_set_hidden(g_fillRect, false);
  constexpr int kSteps = 60;
  resetFlush();
  uint32_t total = 0, worst = 0;
  for (int i = 0; i < kSteps; i++) {
    lv_obj_set_pos(g_fillRect, 33 + 5 * i, 101 + 3 * (i % 20));
    const uint32_t t0 = micros();
    lv_refr_now(g_disp);
    const uint32_t dt = micros() - t0;
    total += dt;
    if (dt > worst) worst = dt;
    esp_task_wdt_reset();
    delay(10);
  }
  Serial.printf("  %d moves: mean %.2f ms, worst %.2f ms\n", kSteps, total / 1000.0f / kSteps, worst / 1000.0f);
  printFlush("  flush totals", total);
  Serial.println("fill test done (screen stays on this test; send radius to go back)");
}

void runJpeg() {
  constexpr int kIter = 100;
  constexpr int kImgW = 320, kImgH = 256;
  constexpr int kDrawX = 72, kDrawY = 104;  // even, roughly centred

  static uint16_t* img = nullptr;
  if (!img) img = static_cast<uint16_t*>(heap_caps_malloc(kImgW * kImgH * 2, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
  if (!img) {
    Serial.println("jpeg: no PSRAM for the image buffer");
    return;
  }
  if (!g_jpeg) g_jpeg = new JPEGDEC();
  if (!g_jpeg) {
    Serial.println("jpeg: out of memory");
    return;
  }

  JpegTarget target{img, kImgW, kImgH};
  auto decodeOnce = [&]() -> bool {
    if (!g_jpeg->openFLASH(M0_FRAME_JPG, M0_FRAME_JPG_LEN, jpegDraw)) return false;
    g_jpeg->setUserPointer(&target);
    // JPEGDEC can also produce high-byte-first words itself
    // (RGB565_BIG_ENDIAN); M0 uses native words, as the GFX call wants them.
    g_jpeg->setPixelType(RGB565_LITTLE_ENDIAN);
    const int ok = g_jpeg->decode(0, 0, 0);
    g_jpeg->close();
    return ok == 1;
  };

  if (g_jpeg->openFLASH(M0_FRAME_JPG, M0_FRAME_JPG_LEN, jpegDraw)) {
    Serial.printf("jpeg: %u bytes, %dx%d, subsample 0x%02x, type %d\n", static_cast<unsigned>(M0_FRAME_JPG_LEN),
                  g_jpeg->getWidth(), g_jpeg->getHeight(), g_jpeg->getSubSample(), g_jpeg->getJPEGType());
    const bool sizeOk = g_jpeg->getWidth() == kImgW && g_jpeg->getHeight() == kImgH;
    g_jpeg->close();
    if (!sizeOk) {
      Serial.println("jpeg: the embedded image is not 320x256, stopping");
      return;
    }
  } else {
    Serial.printf("jpeg: open failed, error %d\n", g_jpeg->getLastError());
    return;
  }

  hw::gfx->fillScreen(0);
  Serial.printf("jpeg: decoding and drawing %d times...\n", kIter);

  uint32_t sumDec = 0, sumDraw = 0, sumAll = 0, worstDec = 0, worstDraw = 0, worstAll = 0;
  int failed = 0;
  for (int i = 0; i < kIter; i++) {
    const uint32_t t0 = micros();
    if (!decodeOnce()) {
      failed++;
      continue;
    }
    const uint32_t t1 = micros();
    hw::gfx->draw16bitRGBBitmap(kDrawX, kDrawY, img, kImgW, kImgH);
    const uint32_t t2 = micros();
    const uint32_t dec = t1 - t0, drw = t2 - t1, all = t2 - t0;
    sumDec += dec;
    sumDraw += drw;
    sumAll += all;
    if (dec > worstDec) worstDec = dec;
    if (drw > worstDraw) worstDraw = drw;
    if (all > worstAll) worstAll = all;
    esp_task_wdt_reset();
  }
  const int n = kIter - failed;
  if (n > 0) {
    Serial.printf("jpeg decode: mean %.2f ms, worst %.2f ms\n", sumDec / 1000.0f / n, worstDec / 1000.0f);
    Serial.printf("jpeg draw:   mean %.2f ms, worst %.2f ms\n", sumDraw / 1000.0f / n, worstDraw / 1000.0f);
    Serial.printf("jpeg total:  mean %.2f ms, worst %.2f ms (%d good, %d failed)\n", sumAll / 1000.0f / n,
                  worstAll / 1000.0f, n, failed);
  } else {
    Serial.printf("jpeg: every decode failed, last error %d\n", g_jpeg->getLastError());
  }

  pump(2000);  // leave the picture up for a look
  // LVGL does not know the panel was drawn on behind its back: repaint it.
  lv_obj_invalidate(lv_screen_active());
  lv_refr_now(g_disp);
}

#if CHATQ_DEV

void shot() {
  // tagged rows, not one binary block: another task may print in between
  static char line[(kW * 2 + 2) / 3 * 4 + 1];
  uint16_t* frame = static_cast<uint16_t*>(heap_caps_calloc(kW * kH, 2, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT));
  if (!frame) {
    Serial.println("shot: no PSRAM for the frame");
    return;
  }
  g_shot = frame;
  lv_obj_invalidate(lv_screen_active());
  lv_refr_now(g_disp);
  g_shot = nullptr;
  Serial.printf("shot: %d %d\n", kW, kH);
  for (int y = 0; y < kH; y++) {
    size_t n = 0;
    mbedtls_base64_encode(reinterpret_cast<unsigned char*>(line), sizeof(line), &n,
                          reinterpret_cast<const unsigned char*>(frame + y * kW), kW * 2);
    Serial.printf("#%d ", y);
    Serial.println(line);
    esp_task_wdt_reset();
  }
  Serial.println("shot: end");
  heap_caps_free(frame);
}

void tap(int16_t x, int16_t y) { g_finger = {x, y, x, y, 0, kTapMs, 0, false}; }

void hold(int16_t x, int16_t y) { g_finger = {x, y, x, y, 0, kPressMs, 0, false}; }

void drag(int16_t x1, int16_t y1, int16_t x2, int16_t y2) {
  g_finger = {x1, y1, x2, y2, kDragMs, kDragMs + kDragStillMs, 0, false};
}
#endif

void tick() {
  if (!g_disp) {  // LVGL never came up
    esp_task_wdt_reset();
    return;
  }
  lv_timer_handler();
  esp_task_wdt_reset();
  updateReadout();
}

void pump(uint32_t ms) {
  const uint32_t t0 = millis();
  while (millis() - t0 < ms) {
    tick();
    delay(5);
  }
}

}  // namespace ui
