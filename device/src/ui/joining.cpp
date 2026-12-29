#include "joining.h"

#include <Arduino.h>

#include "kit.h"
#include "pen.h"
#if CHATQ_PANEL
#include "panel/panel.h"
#endif

namespace joining {

namespace {

constexpr int kQr = 236, kQrDy = -19;
constexpr int kMid = 233;

struct Paint {
  uint32_t back, rim, ground, head, headBad;  // the screen; a box's edge, its ground and its head's
  uint32_t main, name, key, soft, grey, value, unlit;  // the title and the time's bar; ...; soft: the box at rest
  uint32_t bad, badInk, warn, good;
};
#if CHATQ_PANEL
Paint g_paint{};
void mix() {  // from the theme's; LVGL's plain boxes take no see-through ones
  using hud::panel::blend;
  const hud::panel::Hue& h = hud::panel::hue;
  g_paint = {h.frame, blend(h.frame, h.edge.rgb, h.edge.o / 255.0f), h.frame, blend(h.frame, h.text, 0.09f),
             blend(h.frame, h.red, 0.2f), h.accent, h.dim, h.accent, blend(h.frame, h.accent, 0.62f), h.dim, h.text,
             blend(h.frame, h.track.rgb, h.track.o / 255.0f), h.red, h.red, h.warn, h.busy};
}
#else
// Settings' own
constexpr Paint g_paint = {0x000000, 0xA8332E, 0x12101C, 0x1A1424, 0x3A0E14, pen::kRed, pen::kRed, pen::kCyan, 0x3FA6AE,
                           0xC9C2C4, 0x8FC9CF, 0x3A1418, pen::kRed, 0xFF8A83, pen::kYellow, pen::kGreen};
#endif
// a phone that has joined opens the page by itself; a second code any sooner is
// read by the camera that still points here, and opens a browser instead
constexpr uint32_t kPageMs = 8000;
constexpr uint32_t kMissMs = 7000;  // a try that failed is said large for this long
constexpr int kPips = 14;
constexpr uint32_t kPipMs = 90;
constexpr int kTimeW = 180, kTimeY = 420;

const lv_area_t kCodeBox = {kMid - 126, kMid + kQrDy - 126, kMid + 126, kMid + kQrDy + 126};
const lv_area_t kBox = {kMid - 186, 142, kMid + 186, 324};
const lv_area_t kPipBox = {kMid - 160, 294, kMid + 160, 302};
const lv_area_t kTimeBox = {kMid - kTimeW / 2, kTimeY, kMid + kTimeW / 2, kTimeY + 4};

struct {
  lv_obj_t* scr;
  lv_obj_t *title, *qr, *name[2], *value[2];  // with a code
  lv_obj_t *head, *big, *sub;                 // without
  lv_obj_t *digits, *pc;                      // the PC's code: large with nothing else on show, or under it
  lv_obj_t* time;
} g;

enum class Tone : uint8_t { Calm, Bad, Good };
bool g_coded = false, g_retry = false, g_busy = false, g_way = false;  // g_way: back
Tone g_tone = Tone::Calm;
int g_pip = 0, g_lit = -1;  // the pip that runs; how much of the time's bar is left, pixels
uint32_t g_joinedAt = 0, g_missAt = 0;  // 0: no phone; no failed try
spot::Step g_was = spot::Step::Off;
char g_shown[64] = "";

// ---- the frames

void line(lv_layer_t* l, int x1, int y1, int x2, int y2, uint32_t rgb, int w = 1) {
  lv_draw_line_dsc_t d;
  lv_draw_line_dsc_init(&d);
  d.p1 = {static_cast<lv_value_precise_t>(x1), static_cast<lv_value_precise_t>(y1)};
  d.p2 = {static_cast<lv_value_precise_t>(x2), static_cast<lv_value_precise_t>(y2)};
  d.color = lv_color_hex(rgb);
  d.width = w;
  lv_draw_line(l, &d);
}

void fillBox(lv_layer_t* l, int x1, int y1, int x2, int y2, uint32_t rgb) {
  lv_draw_fill_dsc_t d;
  lv_draw_fill_dsc_init(&d);
  d.color = lv_color_hex(rgb);
  const lv_area_t a = {x1, y1, x2, y2};
  lv_draw_fill(l, &d, &a);
}

// a thin box whose lower right corner is cut
void frame(lv_layer_t* l, const lv_area_t& a, int cut, uint32_t ground, uint32_t rim) {
  fillBox(l, a.x1, a.y1, a.x2, a.y2, ground);
  lv_draw_triangle_dsc_t t;
  lv_draw_triangle_dsc_init(&t);
  t.color = lv_color_hex(g_paint.back);
  t.p[0] = {static_cast<lv_value_precise_t>(a.x2 + 1), static_cast<lv_value_precise_t>(a.y2 - cut)};
  t.p[1] = {static_cast<lv_value_precise_t>(a.x2 + 1), static_cast<lv_value_precise_t>(a.y2 + 1)};
  t.p[2] = {static_cast<lv_value_precise_t>(a.x2 - cut), static_cast<lv_value_precise_t>(a.y2 + 1)};
  lv_draw_triangle(l, &t);
  line(l, a.x1, a.y1, a.x2, a.y1, rim);
  line(l, a.x1, a.y1, a.x1, a.y2, rim);
  line(l, a.x1, a.y2, a.x2 - cut, a.y2, rim);
  line(l, a.x2, a.y1, a.x2, a.y2 - cut, rim);
  line(l, a.x2, a.y2 - cut, a.x2 - cut, a.y2, rim, 2);
}

uint32_t inkOf(Tone t) { return t == Tone::Bad ? g_paint.bad : t == Tone::Good ? g_paint.good : g_paint.soft; }

void draw(lv_event_t* e) {
  lv_layer_t* l = lv_event_get_layer(e);
  // the way back, as the game's own pages have it, and the line under it
  if (g_way) {
    line(l, 113, 54, 127, 45, g_paint.key, 2);
    line(l, 113, 54, 127, 63, g_paint.key, 2);
    line(l, 127, 45, 127, 63, g_paint.key, 2);
  }
  line(l, 118, kHeadEnds, 348, kHeadEnds, g_paint.rim);
  fillBox(l, 118, kHeadEnds - 1, 138, kHeadEnds + 1, g_paint.main);
  fillBox(l, 328, kHeadEnds - 1, 348, kHeadEnds + 1, g_paint.main);
  if (g_coded) {
    frame(l, kCodeBox, 6, 0xFFFFFF, g_paint.rim);
  } else {
    frame(l, kBox, 14, g_paint.ground, g_tone == Tone::Calm ? g_paint.rim : inkOf(g_tone));
    fillBox(l, kBox.x1 + 1, kBox.y1 + 1, kBox.x2 - 1, kBox.y1 + 32, g_tone == Tone::Bad ? g_paint.headBad : g_paint.head);
    fillBox(l, kBox.x1 + 1, kBox.y1, kBox.x2 - 1, kBox.y1, inkOf(g_tone));
    for (int i = 0; g_busy && i < kPips; i++) {
      const int behind = (g_pip - i + kPips) % kPips, x = kPipBox.x1 + 2 + i * 23;
      fillBox(l, x, kPipBox.y1 + 1, x + 17, kPipBox.y2 - 1, behind < 3 ? (behind ? g_paint.soft : g_paint.key) : g_paint.unlit);
    }
  }
  if (g_lit < 0) return;
  fillBox(l, kTimeBox.x1, kTimeBox.y1 + 1, kTimeBox.x2, kTimeBox.y2 - 1, g_paint.unlit);
  if (g_lit) fillBox(l, kTimeBox.x1, kTimeBox.y1, kTimeBox.x1 + g_lit, kTimeBox.y2, g_paint.main);
}

// ---- the words

lv_obj_t* side(const lv_font_t* f, uint32_t rgb, int y, bool right) {
  lv_obj_t* o = kit::label(g.scr, f, rgb, 0, 170);
  lv_obj_set_style_text_align(o, right ? LV_TEXT_ALIGN_RIGHT : LV_TEXT_ALIGN_LEFT, 0);
  lv_obj_set_pos(o, 0, 0);
  lv_obj_align(o, LV_ALIGN_CENTER, right ? 51 : -51, y);
  return o;
}

void ink(lv_obj_t* o, uint32_t rgb) {
  const lv_color_t c = lv_color_hex(rgb);
  if (!lv_color_eq(lv_obj_get_style_text_color(o, LV_PART_MAIN), c)) lv_obj_set_style_text_color(o, c, 0);
}

struct Say {
  const char* code = "";  // a camera's; the rest of its line is two rows of a name and a value
  const char *n0 = "", *v0 = "", *n1 = "", *v1 = "";
  const char *head = "", *big = "", *sub = "";
  const char* digits = "";    // in place of `big`
  const char* pc = nullptr;  // under the rest; " " where none is live
  Tone tone = Tone::Calm;
  bool busy = false, retry = false;
};

void put(const Say& s, bool moving) {
  bool coded = *s.code;
  if (coded && strcmp(s.code, g_shown)) {
    if (lv_qrcode_update(g.qr, s.code, strlen(s.code)) != LV_RESULT_OK) coded = false;
    strlcpy(g_shown, coded ? s.code : "", sizeof(g_shown));
  }
  if (coded != g_coded || s.tone != g_tone || s.busy != g_busy) lv_obj_invalidate(g.scr);
  g_coded = coded;
  g_tone = s.tone;
  g_busy = s.busy;
  g_retry = s.retry;
  kit::show(g.qr, coded);
  // with no picture of a code its words still do
  char words[80] = "";
  if (*s.code && !coded) snprintf(words, sizeof(words), "%s  %s", s.v0, s.v1);
  kit::put(g.name[0], s.pc ? "PC code" : coded ? s.n0 : "");
  kit::put(g.value[0], s.pc ? (*s.pc == ' ' ? "Tap for a new one" : "") : coded ? s.v0 : "");
  kit::put(g.pc, s.pc && *s.pc != ' ' ? s.pc : "");
  kit::put(g.name[1], coded ? s.n1 : "");
  kit::put(g.value[1], coded && !s.pc ? s.v1 : "");
  kit::put(g.head, coded ? "" : *words ? "Type this on the phone" : s.head);
  const char* big = coded ? "" : *words ? words : s.big;
  kit::put(g.big, big);
  // one line stands in the middle of the two
  lv_point_t size;
  const int high = lv_font_get_line_height(&font_title);
  lv_text_get_size(&size, big, &font_title, 0, 0, lv_obj_get_width(g.big), LV_TEXT_FLAG_NONE);
  const int down = size.y > high ? 0 : high / 2 - 2;
  if (lv_obj_get_style_translate_y(g.big, LV_PART_MAIN) != down) lv_obj_set_style_translate_y(g.big, down, 0);
  kit::put(g.sub, coded ? "" : s.sub);
  kit::put(g.digits, s.digits);
  ink(g.head, s.tone == Tone::Bad ? g_paint.badInk : g_paint.grey);
  ink(g.sub, s.retry ? g_paint.key : s.tone == Tone::Calm ? g_paint.value : inkOf(s.tone));
  if (s.busy && moving) {
    const int pip = millis() / kPipMs % kPips;
    if (pip != g_pip) lv_obj_invalidate_area(g.scr, &kPipBox);
    g_pip = pip;
  }
}

// what a try that failed met, for the line under the network's name
void missOf(const spot::View& v, char* out, size_t cap) {
  if (v.unsaved) strlcpy(out, "Joined, but it could not be saved", cap);
  else if (v.met == wlan::State::WrongPassword) strlcpy(out, "Wrong password", cap);
  else if (v.met == wlan::State::NoNetwork) strlcpy(out, "Not found on 2.4 GHz", cap);
  else if (v.met == wlan::State::NoAddress) strlcpy(out, "It gave no address", cap);
  else if (v.reason) snprintf(out, cap, "Could not join, reason %u", v.reason);
  else strlcpy(out, "Could not join, no answer", cap);
}

// the same, for the place beside the way back
const char* briefly(const spot::View& v) {
  if (v.unsaved) return "Not saved";
  switch (v.met) {
    case wlan::State::WrongPassword: return "Wrong password";
    case wlan::State::NoNetwork: return "Not found";
    case wlan::State::NoAddress: return "No address";
    default: return "Could not join";
  }
}

}  // namespace

lv_obj_t* build(lv_event_cb_t touched) {
  g.scr = kit::screen();
#if CHATQ_PANEL
  mix();
  lv_obj_set_style_bg_color(g.scr, lv_color_hex(g_paint.back), 0);
#endif
  lv_obj_add_event_cb(g.scr, touched, LV_EVENT_CLICKED, nullptr);
  lv_obj_add_event_cb(g.scr, draw, LV_EVENT_DRAW_MAIN_END, nullptr);
  g.title = kit::label(g.scr, &font_l, g_paint.main, 54 - kMid, 200, 1);
  g.qr = lv_qrcode_create(g.scr);
  lv_obj_set_clickable(g.qr, false);
  lv_qrcode_set_size(g.qr, kQr);
  lv_qrcode_set_dark_color(g.qr, lv_color_black());
  lv_qrcode_set_light_color(g.qr, lv_color_white());
  lv_qrcode_set_quiet_zone(g.qr, true);
  lv_obj_align(g.qr, LV_ALIGN_CENTER, 0, kQrDy);
  for (int i = 0; i < 2; i++) {
    g.name[i] = side(&font_m, g_paint.name, 126 + i * 26, false);
    g.value[i] = side(&font_m, g_paint.key, 126 + i * 26, true);
  }
  g.head = kit::label(g.scr, &font_m, g_paint.grey, kBox.y1 + 17 - kMid, 340, 1);
  g.big = kit::label(g.scr, &font_title, g_paint.key, 214 - kMid, 340, 2);
  g.digits = kit::label(g.scr, &font_digits, g_paint.key, 218 - kMid, 340);
  lv_obj_set_style_text_letter_space(g.digits, 8, 0);
  g.pc = kit::label(g.scr, &font_title, g_paint.key, 361 - kMid, 170);
  lv_obj_set_style_text_align(g.pc, LV_TEXT_ALIGN_RIGHT, 0);
  lv_obj_align(g.pc, LV_ALIGN_CENTER, 51, 361 - kMid);
  g.sub = kit::label(g.scr, &font_l, g_paint.value, 276 - kMid, 340, 1);
  g.time = kit::label(g.scr, &font_m, g_paint.value, 407 - kMid, 120);
  return g.scr;
}

#if CHATQ_PANEL
void recolour() {  // the head, the title and the line below are inked by each fill()
  mix();
  lv_obj_set_style_bg_color(g.scr, lv_color_hex(g_paint.back), 0);
  for (int i = 0; i < 2; i++) ink(g.name[i], g_paint.name), ink(g.value[i], g_paint.key);
  for (lv_obj_t* o : {g.big, g.digits, g.pc}) ink(o, g_paint.key);
  ink(g.time, g_paint.value);
  lv_obj_invalidate(g.scr);
}
#endif

void opened() {
  g_joinedAt = g_missAt = 0;
  g_was = spot::Step::Off;
}

void fill(const spot::View& v, const Now& n) {
  using spot::Step;
  const uint32_t now = max<uint32_t>(millis(), 1);
  if (!v.phone) g_joinedAt = 0;
  else if (!g_joinedAt) g_joinedAt = now;
  if (g_was == Step::Trying && v.step == Step::Open) g_missAt = now;
  g_was = v.step;

  Say s;
  char code[64], miss[48] = "", split[8] = "";
  if (*n.code) snprintf(split, sizeof(split), "%.3s %s", n.code, n.code + 3);
  bool pc = false;  // the PC's code stands under the rest
  const bool open = v.step == Step::Open, missed = open && v.ssid[0];
  if (missed) missOf(v, miss, sizeof(miss));
  if (!n.hotspot) {
    s.head = "On the PC: Settings, Desk device", s.digits = n.code, s.sub = *n.code ? "Type this code there" : "";
    if (!*n.code) s.big = "Tap for a new code";
  } else if (n.shut) {
    s.head = "Closed", s.big = "The five minutes are over", s.sub = "Tap to open it again", s.tone = Tone::Bad, s.retry = true;
  } else if (v.step == Step::Failed) {
    s.head = "No hotspot", s.big = v.why ? v.why : "", s.sub = "Tap to try again", s.tone = Tone::Bad, s.retry = true, pc = true;
  } else if (v.step == Step::Trying) {
    s.head = "Joining", s.big = v.ssid, s.busy = true;
  } else if (v.step == Step::Joined) {
    s.head = "WiFi added", s.big = v.ssid, s.sub = "Joined and saved", s.tone = Tone::Good;
  } else if (!open) {
    s.head = "Hotspot", s.big = "Looking for networks", s.busy = true, pc = true;
  } else if (missed && (now - g_missAt < kMissMs || (v.phone && v.asked))) {
    s.head = "Not added", s.big = v.ssid, s.sub = miss, s.tone = Tone::Bad;
  } else if (!v.phone) {
    snprintf(code, sizeof(code), "WIFI:T:WPA;S:%s;P:%s;;", v.name, v.pass);
    s.code = code, s.v0 = v.name, s.v1 = v.pass, pc = true;
  } else if (v.asked) {
    s.head = "Phone connected", s.big = "Choose the network on the phone";
  } else if (now - g_joinedAt < kPageMs) {
    s.head = "Phone connected", s.big = "Its page opens by itself", s.sub = "or tap Sign in there", s.busy = true;
  } else {
    s.code = spot::kUrl, s.n0 = "No page?", s.v0 = "Scan this", s.n1 = "or type", s.v1 = "203.0.113.1";
  }
  // over a code the last failure stands where the title does
  const bool told = *s.code && missed;
  kit::put(g.title, told ? briefly(v) : n.hotspot ? "PAIR OR ADD WIFI" : "PAIR");
  ink(g.title, told ? g_paint.warn : g_paint.main);
  if (g_way != n.hotspot) lv_obj_invalidate(g.scr);
  g_way = n.hotspot;
  if (pc) s.pc = *n.code ? split : " ";
  put(s, n.moving);

  const bool ticks = n.hotspot && !n.shut && open;
  char time[8] = "";
  if (ticks) snprintf(time, sizeof(time), "%u:%02u", static_cast<unsigned>(n.left / 60000), static_cast<unsigned>(n.left / 1000 % 60));
  kit::put(g.time, time);
  const int lit = ticks ? static_cast<int>(static_cast<uint64_t>(n.left) * kTimeW / n.most) : -1;
  if (lit != g_lit) lv_obj_invalidate_area(g.scr, &kTimeBox);
  g_lit = lit;
}

bool scanned() { return g_coded; }
bool canRetry() { return g_retry; }

}  // namespace joining
