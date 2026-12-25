// Settings, as the game's own page has them: a list in groups, each choice in a
// thin box between two hollow arrows, a number on a slider, a block that stands
// right for on. And the battery and the WiFi over them.
#include <math.h>

#include "../link/cable.h"
#include "../link/mem.h"
#include "../link/seal.h"
#include "../m0/hw.h"
#include "../skin/store.h"
#include "../sys/chime.h"
#include "../sys/nvs.h"
#include "../sys/wifi.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;
using store::Num;

enum class Row : uint8_t {
  Display, Bright, Night, Rest, Face, Anim, Skin,
  Alerts, Chime, Mute,
  Connection, Carrier, Wifi, Forget,
  System, Restart, Off, Firmware, Pc, Free,
};
constexpr int kRowMost = 20;
enum class Kind : uint8_t { Head, Toggle, Pick, Slide, Go, Hold, Info };

constexpr float kRowTop = 118, kListEnd = 372;                // the list is seen between these
constexpr float kHeadHigh = 42, kRowHigh = 54, kInfoHigh = 34;
constexpr float kLeft = 66, kRight = 404, kCtlL = 214;        // the names begin; the controls end, and begin
constexpr float kCtlMid = (kCtlL + kRight) / 2;
constexpr uint32_t kRim = 0xA8332E, kGround = 0x12101C, kDim = 0x5A2320;
constexpr uint32_t kHoldMs = 800, kRepeatAfter = 400, kRepeatMs = 120;
constexpr uint32_t kWantMs = 4000;

const lv_area_t kListArea = {55, static_cast<int32_t>(kRowTop) - 1, 416, static_cast<int32_t>(kListEnd) + 1};

cqlink::Cfg* g_cfg = nullptr;
bool g_haveCfg = false;
uint32_t g_cfgAt = 0;
char g_host[cqlink::textSize(cqlink::kHostChars)] = "";
Row g_rows[kRowMost];
float g_at[kRowMost + 1];  // where each begins, from the first; the last: where they end
uint32_t g_look[kRowMost] = {};
int g_rowN = 0;
uint32_t g_headLook = 0;

// the scroll, in whole pixels, and where it goes by itself when the finger has thrown it
float g_down = 0, g_downHeld = 0, g_downTo = 0;
float g_speed = 0, g_lastDy = 0;  // pixels a second
uint32_t g_movedAt = 0;

// the finger on a row: the row or -1, the arrow under it, how far a hold has come
int g_press = -1, g_side = 0;
float g_fill = 0;
uint32_t g_repeatAt = 0;
bool g_repeated = false, g_brightMoved = false;

// Mute and the skin are the PC's: what was asked for shows at once, and goes
// back when the PC refuses it or says nothing.
struct Want {
  int to = -1;  // -1: nothing asked for
  uint32_t at = 0, refusals = 0;
};
Want g_mute, g_skin;

void ask(Want& w, int to) { w = {to, g.ms, g.v->refusals}; }

void settle(Want& w, int is) {
  if (w.to >= 0 && (w.to == is || g.v->refusals != w.refusals || g.ms - w.at >= kWantMs)) w.to = -1;
}

Kind kindOf(Row r) {
  switch (r) {
    case Row::Display:
    case Row::Alerts:
    case Row::Connection:
    case Row::System: return Kind::Head;
    case Row::Anim:
    case Row::Mute: return Kind::Toggle;
    case Row::Night:
    case Row::Rest:
    case Row::Face:
    case Row::Skin:
    case Row::Chime:
    case Row::Carrier: return Kind::Pick;
    case Row::Bright: return Kind::Slide;
    case Row::Wifi: return Kind::Go;
    case Row::Forget:
    case Row::Restart:
    case Row::Off: return Kind::Hold;
    default: return Kind::Info;
  }
}

float highOf(Row r) {
  const Kind k = kindOf(r);
  return k == Kind::Head ? kHeadHigh : k == Kind::Info ? kInfoHigh : kRowHigh;
}

const char* nameOf(Row r) {
  switch (r) {
    case Row::Display: return "Display";
    case Row::Bright: return "Brightness";
    case Row::Night: return "Night dimming";
    case Row::Rest: return "Screen off";
    case Row::Face: return "Always on";
    case Row::Anim: return "Animations";
    case Row::Skin: return "Skin";
    case Row::Alerts: return "Alerts";
    case Row::Chime: return "Chime";
    case Row::Mute: return "Mute alerts";
    case Row::Connection: return "Connection";
    case Row::Carrier: return "Connect by";
    case Row::Wifi: return "Pair or add WiFi";
    case Row::Forget: return "Forget this PC";
    case Row::System: return "System";
    case Row::Restart: return "Restart";
    case Row::Off: return "Power off";
    case Row::Firmware: return "Firmware";
    case Row::Pc: return "PC";
    case Row::Free: return "Free storage";
  }
  return "";
}

// ---- the choices

struct Choice {
  int value;
  const char* word;
};
constexpr Choice kNight[] = {{0, "Off"},        {20, "20 to 7"}, {21, "21 to 7"},
                             {22, "22 to 7"},   {23, "23 to 7"}, {24, "0 to 7"}};
constexpr Choice kRest[] = {{-1, "As the PC"}, {1, "1 min"}, {5, "5 min"}, {10, "10 min"}, {30, "30 min"}, {0, "Never"}};
constexpr Choice kFace[] = {{store::kNever, "Off"}, {store::kPlugged, "Plugged in"}, {store::kAlways, "Always"}};
constexpr Choice kCarrier[] = {{store::kAuto, "Auto"}, {store::kWifi, "WiFi"}, {store::kBle, "Bluetooth"}};
constexpr Choice kChime[] = {{0, "Off"}, {20, "20 %"}, {40, "40 %"}, {60, "60 %"}, {80, "80 %"}, {100, "100 %"}};

struct Pick {
  const Choice* list;
  int n;
  Num num;
};
Pick pickOf(Row r) {
  if (r == Row::Night) return {kNight, 6, Num::Night};
  if (r == Row::Rest) return {kRest, 6, Num::Rest};
  if (r == Row::Face) return {kFace, 3, Num::Face};
  if (r == Row::Chime) return {kChime, 6, Num::Chime};
  return {kCarrier, 3, Num::Carrier};
}

int skinNow() {
  if (g_skin.to >= 0 && g_skin.to < g_cfg->skinCount) return g_skin.to;
  for (int i = 0; i < g_cfg->skinCount; i++) {
    if (!strcmp(g_cfg->skins[i].id, g_cfg->skin)) return i;
  }
  return 0;
}

int countOf(Row r) { return r == Row::Skin ? g_cfg->skinCount : pickOf(r).n; }
int indexOf(Row r) {
  if (r == Row::Skin) return skinNow();
  const Pick p = pickOf(r);
  const int v = store::num(p.num);
  for (int i = 0; i < p.n; i++) {
    if (p.list[i].value == v) return i;
  }
  return 0;
}

bool onOf(Row r) { return r == Row::Anim ? g.anim : g_mute.to >= 0 ? g_mute.to : g_cfg->mute; }

// what a row says besides its name
void valueOf(Row r, char* out, size_t cap) {
  out[0] = 0;
  switch (r) {
    case Row::Bright: snprintf(out, cap, "%d", g.bright); break;
    case Row::Skin: strlcpy(out, g_cfg->skins[skinNow()].name, cap); break;
    case Row::Firmware: strlcpy(out, cqlink::cable::kFwVersion, cap); break;
    case Row::Pc: strlcpy(out, *g.v->host ? g.v->host : *g_host ? g_host : "none", cap); break;
    case Row::Free: snprintf(out, cap, "%.1f MB", skin::store::freeBytes() / 1048576.0f); break;
    default:
      if (kindOf(r) == Kind::Pick) strlcpy(out, pickOf(r).list[indexOf(r)].word, cap);
      else if (kindOf(r) == Kind::Toggle) strlcpy(out, onOf(r) ? "ON" : "OFF", cap);
  }
}

void readPower();

float downMost() { return max(0.0f, g_at[g_rowN] - (kListEnd - kRowTop)); }

void readCfg() {
  g_cfgAt = g.ms;
  if (!g_cfg) g_cfg = static_cast<cqlink::Cfg*>(cqlink::psAlloc(sizeof(cqlink::Cfg)));
  g_haveCfg = g_cfg && g.v->up && cqlink::tcp::config(*g_cfg);
  if (g_haveCfg) {
    settle(g_mute, g_cfg->mute);
    const Want asked = g_skin;
    g_skin.to = -1;
    const int is = skinNow();  // the PC's own
    g_skin = asked;
    settle(g_skin, is);
  } else {
    g_mute.to = g_skin.to = -1;
  }
  const bool mute = g_haveCfg && g_cfg->hasMute, skin = g_haveCfg && g_cfg->skinCount > 1;
  static uint32_t had = 0;
  uint32_t has = 0;
  g_rowN = 0;
  float y = 0;
  for (int i = 0; i < kRowMost; i++) {
    const Row r = static_cast<Row>(i);
    if ((r == Row::Skin && !skin) || (r == Row::Mute && !mute)) continue;
    g_at[g_rowN] = y;
    g_rows[g_rowN++] = r;
    has |= 1u << i;
    y += highOf(r);
  }
  g_at[g_rowN] = y;
  if (has == had) return;
  // another list: what stands under the finger now is not what it pressed
  had = has;
  g_press = -1;
  g_fill = 0;
  g_repeated = true;
  g_down = min(g_down, downMost());
  g_downTo = min(g_downTo, downMost());
  g_downHeld = min(g_downHeld, downMost());
  glass::dirty(glass::Over, kListArea);
}

lv_area_t rowArea(int i) {
  const float y = kRowTop + g_at[i] - g_down;
  lv_area_t a = pen::area(56, y, 354, g_at[i + 1] - g_at[i]);
  a.y1 = max<int32_t>(a.y1, kRowTop - 1), a.y2 = min<int32_t>(a.y2, kListEnd + 1);
  return a;
}

const lv_area_t kMovedArea = {kListArea.x1, kListArea.y1, 410, kListArea.y2}, kBarArea = {411, kListArea.y1, 416, kListArea.y2};

void scrollTo(float to) {
  to = roundf(constrain(to, 0.0f, downMost()));  // a line of one pixel stays one
  if (to == g_down) return;
  const int up = static_cast<int>(to - g_down);
  g_down = to;
  glass::slide(glass::Over, kMovedArea, -up);
  glass::dirty(glass::Over, kBarArea);
}

int rowAt(float x, float y) {
  if (x < 50 || x > 416 || y < kRowTop || y >= kListEnd) return -1;
  for (int i = 0; i < g_rowN; i++) {
    if (y - kRowTop + g_down < g_at[i + 1]) return i;
  }
  return -1;
}

// a step of a choice or of the slider: -1 or 1
void step(Row r, int by) {
  if (r == Row::Bright) {
    const int to = constrain((g.bright / 10 + by) * 10, 10, 100);
    if (to == g.bright) return;
    g.bright = to;
    hw::brightness(to);
    g_brightMoved = true;
    return;
  }
  const int was = indexOf(r), to = constrain(was + by, 0, countOf(r) - 1);
  if (to == was) return;
  if (r == Row::Skin) {
    ask(g_skin, to);
    cqlink::tcp::act("skin", "", g_cfg->skins[to].id);
    return;
  }
  const Pick p = pickOf(r);
  store::saveNum(p.num, p.list[to].value);
  if (r == Row::Carrier) cqlink::tcp::carrier();
  if (r == Row::Chime) chime::play(p.list[to].value);  // how loud that is
}

// ---- how a row looks

void frame(lv_layer_t* l, float x, float y, float w, float h, float cut, uint32_t ground, uint8_t o, uint32_t rim) {
  pen::Pt p[8];
  const int n = pen::cut(p, x, y, w, h, 0, 0, cut, 0);
  pen::poly(l, p, n, ground, o);
  pen::loop(l, p, n, 1, rim);
}

// `way` -1 or 1; `on`: there is more that way
void arrow(lv_layer_t* l, float x, float y, int way, bool on, bool pressed) {
  const pen::Pt p[3] = {{x + 7 * way, y}, {x - 6 * way, y - 8}, {x - 6 * way, y + 8}};
  if (pressed) pen::poly(l, p, 3, pen::kCyan);
  pen::loop(l, p, 3, 2, pen::kCyan, on ? 255 : 80);
}

void drawRow(lv_layer_t* l, int i, float y) {
  const Row r = g_rows[i];
  const Kind kind = kindOf(r);
  const char* name = nameOf(r);
  const bool pressed = g_press == i;
  char value[cqlink::textSize(cqlink::kHostChars)];
  valueOf(r, value, sizeof(value));
  if (kind == Kind::Head) {
    pen::fill(l, 56, y + 6, 354, 30, 0x1A1424, 170);
    pen::fill(l, 56, y + 6, 354, 1, 0x3FA6AE);
    return pen::text(l, name, &font_m, kLeft, y + 28, 0xC9C2C4);
  }
  if (kind == Kind::Info) {
    char t[sizeof(value) + 4];
    uint16_t at;
    pen::text(l, name, &font_m, kLeft, y + 23, pen::kRed);
    if (pen::wrap(&font_m, value, 200, 1, t, sizeof(t), &at)) {
      pen::text(l, t, &font_m, kRight, y + 23, 0x8FC9CF, Al::Right);
    }
    return;
  }
  const float mid = y + kRowHigh / 2;
  if (kind == Kind::Go || kind == Kind::Hold) {
    const bool go = kind == Kind::Go;
    frame(l, kLeft, mid - 20, kRight - kLeft, 40, 10, pressed && go ? 0x123A40 : kGround, 210, kRim);
    if (pressed && g_fill > 0) pen::fill(l, kLeft + 1, mid - 19, (kRight - kLeft - 10) * g_fill, 39, 0x8E2C2C);
    pen::text(l, name, &font_l, kC, mid + 8, go ? pen::kCyan : pen::kRed, Al::Mid);
    if (!go) pen::text(l, "hold", &font_s, kRight - 14, mid + 6, 0xB98A8E, Al::Right);
    return;
  }
  pen::text(l, name, &font_l, kLeft, mid + 8, pen::kRed);
  if (kind == Kind::Toggle) {
    const bool on = onOf(r);
    frame(l, kRight - 74, mid - 17, 74, 34, 9, kGround, 210, kRim);
    if (on) frame(l, kRight - 36, mid - 14, 33, 28, 8, 0x4CC3CE, 255, pen::kCyan);
    else frame(l, kRight - 71, mid - 14, 33, 28, 8, 0x8E2C2C, 255, pen::kRed);
    return pen::text(l, value, &font_l, kRight - 84, mid + 8, on ? pen::kCyan : pen::kRed, Al::Right);
  }
  frame(l, kCtlL, mid - 19, kRight - kCtlL, 38, 9, kGround, 210, kRim);
  const bool slide = kind == Kind::Slide;
  const int n = slide ? 0 : countOf(r), at = slide ? 0 : indexOf(r);
  const bool less = slide ? g.bright > 10 : at > 0, more = slide ? g.bright < 100 : at < n - 1;
  arrow(l, kCtlL + 17, mid, -1, less, pressed && g_side < 0);
  arrow(l, kRight - 17, mid, 1, more, pressed && g_side > 0);
  if (slide) {
    constexpr float kFrom = kCtlL + 36, kTo = kRight - 36, kKnob = 42;
    pen::fill(l, kFrom, mid - 1, kTo - kFrom, 2, 0x862B25);
    const float x = kFrom + (kTo - kFrom - kKnob) * constrain((g.bright - 10) / 90.0f, 0.0f, 1.0f);
    frame(l, roundf(x), mid - 14, kKnob, 28, 8, 0x5A1D20, 255, pen::kRed);
    return pen::text(l, value, &font_m, roundf(x) + kKnob / 2, mid + 7, pen::kCyan, Al::Mid);
  }
  char t[sizeof(value) + 4];
  uint16_t from;
  if (pen::wrap(&font_l, value, 124, 1, t, sizeof(t), &from)) {
    pen::text(l, t, &font_l, kCtlMid, mid + 6, pen::kCyan, Al::Mid);
  }
  const float x0 = kCtlMid - (n * 15 - 3) / 2.0f;
  for (int k = 0; k < n; k++) pen::fill(l, x0 + k * 15, mid + 12, 12, 2, k == at ? pen::kCyan : kDim);
}

// ---- the battery and the WiFi, over the list
// Drawn as the game's own icons are: one flat colour, straight strokes, corners
// cut at 45 degrees, and what is on top cut out of what is under it.

int g_cell = -1;  // the battery in percent, below 0 with none
hw::Supply g_supply{};
int g_waves = 0;  // of the WiFi's three, 0 while it is not joined
wlan::State g_air = wlan::State::None;
uint32_t g_powerAt = 0;

void readPower() {
  g_powerAt = g.ms;
  g_cell = hw::batteryPercent();
  g_supply = hw::supply();
  g_air = wlan::state();
  const int s = wlan::rssi();
  g_waves = g_air != wlan::State::Joined ? 0 : s > 0 || s >= -60 ? 3 : s >= -72 ? 2 : 1;
}

bool onBluetooth() { return g.v->up && g.v->ble; }

uint32_t powerLook() {
  return (g_cell + 1) * 512u + g_supply.in * 256u + g_supply.charging * 128u + onBluetooth() * 64u +
         g_waves * 8u + static_cast<uint32_t>(g_air);
}

constexpr float kCellW = 48, kCellH = 20, kNub = 4, kGap = 8, kFanW = 32;
constexpr uint32_t kWell = 0x0B1216;  // inside an icon

// its gauge and its number; how wide the two are
float cellWide() {
  char t[8];
  snprintf(t, sizeof(t), "%d%%", g_cell);
  return kCellW + kNub + kGap + pen::width(&font_m, t);
}

// `x` its left, `y` its middle. On USB power a bolt is cut through it, and all of it is yellow while it charges.
void battery(lv_layer_t* l, float x, float y) {
  const uint32_t rgb = g_supply.charging ? pen::kYellow : g_cell <= 15 && !g_supply.in ? pen::kRed : pen::kCyan;
  pen::Pt p[8];
  const int n = pen::cut(p, x, y - kCellH / 2, kCellW, kCellH, 4, 4, 4, 4);
  pen::poly(l, p, n, kWell, 230);
  pen::loop(l, p, n, 2, rgb);
  pen::fill(l, x + kCellW + 1, y - 4, kNub, 8, rgb);
  const int lit = (min(g_cell, 100) * 3 + 99) / 100;
  for (int i = 0; i < lit; i++) {
    if (i == 1 && g_supply.in) continue;  // the bolt's place
    pen::fill(l, x + 4 + i * 14, y - 6, 12, 12, rgb);
  }
  if (g_supply.in) {
    const float mid = x + kCellW / 2;
    for (float off : {-2.5f, 2.5f}) bolt(l, mid + off, y, 1.2f, kWell);
    bolt(l, mid, y, 1.2f, rgb);
  }
  char t[8];
  snprintf(t, sizeof(t), "%d%%", g_cell);
  pen::text(l, t, &font_m, x + kCellW + kNub + kGap, y + 6, rgb);
}

// The WiFi's fan: a square dot and three bent bars, as many lit as the signal is strong.
// Not joined: none lit, and red with a stroke through it unless it is still joining.
void fan(lv_layer_t* l, float x, float y) {
  const bool out = g_air != wlan::State::Joined && g_air != wlan::State::Connecting &&
                   store::num(Num::Carrier) != store::kBle;
  const uint32_t rgb = out ? pen::kRed : pen::kCyan;
  pen::fill(l, x - 2, y + 8, 4, 4, rgb, g_waves ? 255 : 90);
  for (int i = 0; i < 3; i++) {
    const uint8_t o = i < g_waves ? 255 : 70;
    const float top = y + 4 - i * 7, knee = 3 + i * 3, end = 6 + i * 5, foot = top + end - knee;
    pen::line(l, {x - knee, top}, {x + knee, top}, 3, rgb, o);
    for (float side : {-1.0f, 1.0f}) pen::line(l, {x + side * knee, top}, {x + side * end, foot}, 3, rgb, o);
  }
  if (out) pen::line(l, {x - 12, y - 11}, {x + 12, y + 12}, 2.4f, pen::kRed);
}

// The title's cog, 22 across
void cog(lv_layer_t* l, float x, float y, uint32_t rgb) {
  for (int i = 0; i < 8; i++) {
    const float a = i * static_cast<float>(M_PI) / 4, c = cosf(a), s = sinf(a);
    pen::line(l, {x + 5 * c, y + 5 * s}, {x + 11 * c, y + 11 * s}, 4, rgb);
  }
  pen::Pt p[8];
  pen::poly(l, p, pen::cut(p, x - 8, y - 8, 16, 16, 4.7f, 4.7f, 4.7f, 4.7f), rgb);
  pen::fill(l, x - 3, y - 3, 6, 6, kWell);
}

const lv_area_t kHeadArea = {60, 32, 406, 72};

// what the WiFi lacks is said in words too: the fan cannot tell a wrong password
const char* airWord() {
  if (onBluetooth()) return "on Bluetooth";
  if (store::num(Num::Carrier) == store::kBle) return "Bluetooth only";
  return g_air == wlan::State::Joined ? "" : wlan::word(g_air);
}

}  // namespace

// ---- settings

void settingsOpen() {
  g_down = g_downTo = 0;
  g_press = -1;
  g_mute.to = g_skin.to = -1;
  store::Config c;
  store::get(c);
  strlcpy(g_host, c.host, sizeof(g_host));
  cqlink::wipe(&c, sizeof(c));
  readPower();
  readCfg();
}

void settingsTick() {
  if (g.ms - g_powerAt >= 1000) readPower();
  if (g.ms - g_cfgAt >= (g_mute.to >= 0 || g_skin.to >= 0 ? 100 : 1000)) readCfg();
  static uint32_t at = 0;
  const float gone = min<uint32_t>(g.ms - at, 100) / 33.0f;
  at = g.ms;
  if (g_down != g_downTo) {
    const float to = g_down + (g_downTo - g_down) * (1 - powf(0.8f, gone));
    // a pixel at least, or a short pass would round to where it stands
    scrollTo(fabsf(to - g_down) < 1 ? g_down + (g_downTo > g_down ? 1 : -1) : to);
  }
  for (int i = 0; i < g_rowN; i++) {
    char t[cqlink::textSize(cqlink::kHostChars)];
    valueOf(g_rows[i], t, sizeof(t));
    uint32_t h = kit::idOf(t) + static_cast<uint32_t>(g_rows[i]) * 977u;
    if (g_press == i) h += 1 + (g_side + 2) * 64u + static_cast<uint32_t>(g_fill * 32) * 4096u;
    if (h == g_look[i]) continue;
    g_look[i] = h;
    const lv_area_t a = rowArea(i);
    if (a.y1 <= a.y2) glass::dirty(glass::Over, a);
  }
  const uint32_t head = powerLook() * 31u + kit::idOf(airWord());
  if (head != g_headLook) {
    g_headLook = head;
    glass::dirty(glass::Over, kHeadArea);
  }
}

void settingsHold() {
  g_downHeld = g_downTo = g_down;
  g_speed = g_lastDy = 0;
  g_movedAt = g.ms;
}

void settingsScroll(float dy) {
  if (const uint32_t ms = g.ms - g_movedAt; ms >= 15) {
    g_speed = pen::mix(g_speed, (g_lastDy - dy) * 1000 / ms, 0.5f);
    g_lastDy = dy;
    g_movedAt = g.ms;
  }
  scrollTo(g_downHeld - dy);
  g_downTo = g_down;
}

// Down only from the title, or from the first head while it stands under that:
// from the rows it means the list, though that has no more above. Sideways not
// from the arrows and the slider, which a finger there means to move.
bool settingsPulls(float x, float y, bool down) {
  if (down) return y < (g_down < 1 ? kRowTop + g_at[1] : kRowTop - 8);
  return y < kRowTop || x < kCtlL - 8;
}

void settingsThrow() {
  if (!g.anim || fabsf(g_speed) < 150) return;
  g_downTo = roundf(constrain(g_down + g_speed * 0.35f, 0.0f, downMost()));
}

void settingsDown(float x, float y) {
  g_press = -1;
  if (g_down != g_downTo) {  // it stops a list on its way, and is no tap
    g_downTo = g_down;
    g_repeated = true;
    return;
  }
  g_repeated = false;
  g_fill = 0;
  const int i = rowAt(x, y);
  if (i < 0) return;
  const Kind k = kindOf(g_rows[i]);
  if (k == Kind::Head || k == Kind::Info) return;
  if ((k == Kind::Pick || k == Kind::Slide) && x < kCtlL - 8) return;  // its name
  g_press = i;
  g_side = k == Kind::Pick || k == Kind::Slide ? (x < kCtlMid ? -1 : 1) : 0;
}

bool settingsHeld(uint32_t held, const Hooks& hooks) {
  if (g_press < 0 || g_press >= g_rowN) return false;
  const Row r = g_rows[g_press];
  if (kindOf(r) == Kind::Slide && held >= kRepeatAfter && g.ms - g_repeatAt >= kRepeatMs) {
    g_repeatAt = g.ms;
    g_repeated = true;
    step(r, g_side);
  }
  if (kindOf(r) != Kind::Hold) return false;
  g_fill = min(1.0f, held / static_cast<float>(kHoldMs));
  if (g_fill < 1) return false;
  settingsLet();
  if (r == Row::Forget) hooks.forget();
  else if (r == Row::Restart) hooks.restart();
  else hooks.powerOff();
  return true;
}

void settingsLet() {
  g_press = -1;
  g_fill = 0;
  if (!g_brightMoved) return;
  g_brightMoved = false;
  store::saveBright(g.bright);
}

bool settingsTap(float x, float y, const Hooks& hooks) {
  if (g_repeated) return true;  // before the rows: a touch beside them stops a list too, and closes nothing
  const int i = rowAt(x, y);
  if (i < 0) return false;
  if (i != g_press) return true;
  const Row r = g_rows[i];
  switch (kindOf(r)) {
    case Kind::Toggle:
      if (r == Row::Anim) {
        g.anim = !g.anim;
        store::saveAnim(g.anim);
      } else {
        const bool to = !onOf(r);
        ask(g_mute, to);
        cqlink::tcp::act("mute", "", to ? "on" : "off");
      }
      break;
    case Kind::Pick:
    case Kind::Slide: step(r, g_side); break;
    case Kind::Go: hooks.pairOrWifi(); break;
    default: break;  // held, not tapped
  }
  return true;
}

void drawSettings(lv_layer_t* l) {
  const float half = pen::width(&font_l, "SETTINGS") / 2.0f;
  cog(l, roundf(kC - half - 4), 93, pen::kRed);
  pen::text(l, "SETTINGS", &font_l, kC + 15, 101, pen::kCyan, Al::Mid);
  const lv_area_t whole = l->_clip_area;
  if (pen::narrow(l, kListArea)) {
    for (int i = 0; i < g_rowN; i++) {
      const float y = kRowTop + g_at[i] - g_down;
      if (pen::touches(l, pen::area(56, y, 354, g_at[i + 1] - g_at[i]))) drawRow(l, i, y);
    }
    if (const float most = downMost(); most > 0) {
      const float high = kListEnd - kRowTop, th = high * high / (high + most);
      pen::fill(l, 412, kRowTop + (high - th) * g_down / most, 3, th, pen::kRed);
    }
  }
  l->_clip_area = whole;
  if (!pen::touches(l, kHeadArea)) return;
  const char* why = airWord();
  constexpr float kApart = 24, y = 52;
  const float cell = g_cell < 0 ? 0 : cellWide() + kApart, words = *why ? kGap + pen::width(&font_m, why) : 0;
  float x = kC - (cell + kFanW + words) / 2;
  if (g_cell >= 0) battery(l, x, y);
  x += cell + kFanW / 2;
  fan(l, x, y);
  if (*why) pen::text(l, why, &font_m, x + kFanW / 2 + kGap, y + 6, 0x8FC9CF);
}

}  // namespace hud
