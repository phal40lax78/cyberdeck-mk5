// Settings, as Panel view has them: a list in groups, a choice in a box with a
// chevron, a level on a slider. And the battery and the WiFi over them.
#include <math.h>

#include "../../link/cable.h"
#include "../../link/mem.h"
#include "../../link/seal.h"
#include "../../m0/hw.h"
#include "../../skin/store.h"
#include "../../sys/chime.h"
#include "../../sys/nvs.h"
#include "../../sys/wifi.h"
#include "panel.h"

namespace hud {

namespace {

using pen::Al;
using store::Num;

// In the order they are listed: what the first screenful does not hold comes after it.
enum class Row : uint8_t {
  Display, Bright, Rest, Face,
  Alerts, Chime, Mute,
  Connection, Carrier, Wifi, Forget,
  System, Night, Anim, Restart, Off, Firmware, Pc, Free,
};
constexpr int kRowMost = 19;
enum class Kind : uint8_t { Head, Toggle, Pick, Slide, Go, Hold, Info };

constexpr float kRowTop = 82, kListEnd = 427;  // the list is seen between these
constexpr float kFoot = 372;                   // where the last row ends, scrolled all the way
constexpr float kLabelX = 72, kCtlL = 204, kBoxW = 190, kBoxH = 30;
constexpr float kTrackX = 212, kTrackW = 130, kCtlMid = kTrackX + kTrackW / 2;
constexpr uint32_t kHoldMs = 800, kRepeatAfter = 400, kRepeatMs = 120;
constexpr uint32_t kWantMs = 4000;

const lv_area_t kListArea = {60, static_cast<int32_t>(kRowTop) - 1, 406, static_cast<int32_t>(kListEnd) + 1};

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

// the finger on a row: the row or -1, the half of the slider under it, how far a hold has come
int g_press = -1, g_side = 0;
float g_fill = 0;
uint32_t g_repeatAt = 0;
bool g_repeated = false, g_brightMoved = false;

// Mute is the PC's: what was asked for shows at once, and goes back when the PC
// refuses it or says nothing.
struct Want {
  int to = -1;  // -1: nothing asked for
  uint32_t at = 0, refusals = 0;
};
Want g_mute;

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
    case Row::Carrier: return Kind::Pick;
    case Row::Bright:
    case Row::Chime: return Kind::Slide;
    case Row::Wifi: return Kind::Go;
    case Row::Forget:
    case Row::Restart:
    case Row::Off: return Kind::Hold;
    default: return Kind::Info;
  }
}

// a head stands lower under a box than at the top
float highOf(Row r) {
  switch (kindOf(r)) {
    case Kind::Head: return r == Row::Display ? 34 : r == Row::Connection ? 40 : 41;
    case Kind::Slide: return 37;
    case Kind::Info: return 34;
    default: return 39;
  }
}

const char* nameOf(Row r) {
  switch (r) {
    case Row::Display: return "Display";
    case Row::Bright: return "Brightness";
    case Row::Night: return "Night dimming";
    case Row::Rest: return "Screen off";
    case Row::Face: return "Always on";
    case Row::Anim: return "Animations";
    case Row::Alerts: return "Alerts";
    case Row::Chime: return "Chime";
    case Row::Mute: return "Mute alerts";
    case Row::Connection: return "Connection";
    case Row::Carrier: return "Connect by";
    case Row::Wifi: return "Pair or add WiFi";
    case Row::Forget: return "Forget this PC";
    case Row::System: return "System";
    case Row::Restart: return "Reboot";
    case Row::Off: return "Power off";
    case Row::Firmware: return "Firmware";
    case Row::Pc: return "PC";
    case Row::Free: return "Free storage";
  }
  return "";
}

// what the box of an action row says
const char* actOf(Row r) {
  return r == Row::Wifi ? "Pair" : r == Row::Forget ? "Forget" : r == Row::Restart ? "Reboot" : "Power off";
}

// ---- the choices

struct Choice {
  int value;
  const char* word;
};
constexpr Choice kNight[] = {{0, "Off"},        {20, "20 to 7"}, {21, "21 to 7"},
                             {22, "22 to 7"},   {23, "23 to 7"}, {24, "0 to 7"}};
constexpr Choice kRest[] = {{-1, "As the PC"},   {1, "1 minute"},    {5, "5 minutes"},
                            {10, "10 minutes"}, {30, "30 minutes"}, {0, "Never"}};
constexpr Choice kFace[] = {{store::kNever, "Off"}, {store::kPlugged, "Plugged in"}, {store::kAlways, "Always"}};
constexpr Choice kCarrier[] = {{store::kAuto, "Auto"}, {store::kWifi, "WiFi"}, {store::kBle, "Bluetooth"}};
constexpr Choice kChime[] = {{0, "0%"}, {20, "20%"}, {40, "40%"}, {60, "60%"}, {80, "80%"}, {100, "100%"}};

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

int indexOf(Row r) {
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
    case Row::Bright: snprintf(out, cap, "%d%%", g.bright); break;
    case Row::Chime: snprintf(out, cap, "%d%%", static_cast<int>(store::num(Num::Chime))); break;
    case Row::Firmware: strlcpy(out, cqlink::cable::kFwVersion, cap); break;
    case Row::Pc: strlcpy(out, *g.v->host ? g.v->host : *g_host ? g_host : "none", cap); break;
    case Row::Free: snprintf(out, cap, "%.1f MB", skin::store::freeBytes() / 1048576.0f); break;
    default:
      if (kindOf(r) == Kind::Pick) strlcpy(out, pickOf(r).list[indexOf(r)].word, cap);
      else if (kindOf(r) == Kind::Toggle) strlcpy(out, onOf(r) ? "On" : "Off", cap);
  }
}

void readPower();

float downMost() { return max(0.0f, g_at[g_rowN] - (kFoot - kRowTop)); }

void readCfg() {
  g_cfgAt = g.ms;
  if (!g_cfg) g_cfg = static_cast<cqlink::Cfg*>(cqlink::psAlloc(sizeof(cqlink::Cfg)));
  g_haveCfg = g_cfg && g.v->up && cqlink::tcp::config(*g_cfg);
  if (g_haveCfg) settle(g_mute, g_cfg->mute);
  else g_mute.to = -1;
  const bool mute = g_haveCfg && g_cfg->hasMute;
  static uint32_t had = 0;
  uint32_t has = 0;
  g_rowN = 0;
  float y = 0;
  for (int i = 0; i < kRowMost; i++) {
    const Row r = static_cast<Row>(i);
    if (r == Row::Mute && !mute) continue;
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
  lv_area_t a = pen::area(61, y, 343, g_at[i + 1] - g_at[i]);
  a.y1 = max<int32_t>(a.y1, kListArea.y1), a.y2 = min<int32_t>(a.y2, kListArea.y2);
  return a;
}

void scrollTo(float to) {
  to = roundf(constrain(to, 0.0f, downMost()));  // a line of one pixel stays one
  if (to == g_down) return;
  const int up = static_cast<int>(to - g_down);
  g_down = to;
  glass::slide(glass::Over, kListArea, -up);
}

int rowAt(float x, float y) {
  if (x < 50 || x > 416 || y < kRowTop || y >= kListEnd) return -1;
  for (int i = 0; i < g_rowN; i++) {
    if (y - kRowTop + g_down < g_at[i + 1]) return i;
  }
  return -1;
}

// the next value of a choice, round to the first; or a step of a slider, -1 or 1
void step(Row r, int by) {
  if (r == Row::Bright) {
    const int to = constrain((g.bright / 10 + by) * 10, 10, 100);
    if (to == g.bright) return;
    g.bright = to;
    hw::brightness(to);
    g_brightMoved = true;
    return;
  }
  const Pick p = pickOf(r);
  const int was = indexOf(r);
  const int to = kindOf(r) == Kind::Pick ? (was + 1) % p.n : constrain(was + by, 0, p.n - 1);
  if (to == was) return;
  store::saveNum(p.num, p.list[to].value);
  if (r == Row::Carrier) cqlink::tcp::carrier();
  if (r == Row::Chime) chime::play(p.list[to].value);  // how loud that is
}

// ---- how a row looks

// one line of `s`, cut with an ellipsis at `w`
void cutText(lv_layer_t* l, const char* s, const lv_font_t* f, int w, float x, float y, uint32_t rgb) {
  char t[cqlink::textSize(cqlink::kHostChars) + 4];
  uint16_t at;
  if (pen::wrap(f, s, w, 1, t, sizeof(t), &at)) pen::text(l, t, f, x, y, rgb);
}

void box(lv_layer_t* l, float y) {
  panel::rrFill(l, kCtlL, y, kBoxW, kBoxH, 4, panel::hue.input);
  panel::rrLine(l, kCtlL, y, kBoxW, kBoxH, 4, 1.3f, panel::hue.box.rgb, panel::hue.box.o);
}

// `top` is where the row's slot begins
void drawRow(lv_layer_t* l, int i, float top) {
  const Row r = g_rows[i];
  const Kind kind = kindOf(r);
  const char* name = nameOf(r);
  if (kind == Kind::Head) {
    return pen::text(l, name, &font_l, kLabelX, top + (r == Row::Display ? 24 : 31), panel::hue.text);
  }
  const float y = top + 4, base = y + 20;
  const int room = static_cast<int>(kCtlL - kLabelX) - 4;
  pen::text(l, name, pen::width(&font_m, name) <= room ? &font_m : &font_s, kLabelX, base, panel::hue.text);
  char value[cqlink::textSize(cqlink::kHostChars)];
  valueOf(r, value, sizeof(value));
  if (kind == Kind::Info) return cutText(l, value, &font_m, kBoxW - 10, kCtlL + 10, base, panel::hue.dim);
  if (kind == Kind::Slide) {
    const float p = constrain((r == Row::Bright ? g.bright : static_cast<int>(store::num(Num::Chime))) / 100.0f, 0.0f, 1.0f);
    pen::fill(l, kTrackX, y + 14, kTrackW, 2, panel::hue.edge.rgb, panel::hue.edge.o);
    pen::fill(l, kTrackX, y + 14, kTrackW * p, 2, panel::hue.accent);
    pen::disc(l, kTrackX + kTrackW * p, y + 15, 7.5f, panel::hue.accent);
    return pen::text(l, value, &font_m, kTrackX + kTrackW + 14, base, panel::hue.text);
  }
  box(l, y);
  if (kind == Kind::Go || kind == Kind::Hold) {
    if (g_press == i && g_fill > 0.05f) {
      panel::rrFill(l, kCtlL + 1, y + 1, (kBoxW - 2) * g_fill, kBoxH - 2, 3, panel::hue.red, 120);
    }
    pen::text(l, actOf(r), &font_m, kCtlL + 10, base, panel::hue.text);
    if (kind == Kind::Hold) pen::text(l, "hold", &font_s, kCtlL + kBoxW - 10, base, panel::hue.faint, Al::Right);
    return;
  }
  cutText(l, value, &font_m, kBoxW - 38, kCtlL + 10, base, panel::hue.text);
  constexpr float kChevX = kCtlL + kBoxW - 20;
  const panel::Seg chevron[2] = {{kChevX, y + 13, kChevX + 5, y + 18}, {kChevX + 5, y + 18, kChevX + 10, y + 13}};
  panel::stroke(l, chevron, 2, 1.6f, panel::hue.dim);
}

// ---- the battery and the WiFi, over the list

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

constexpr float kStatusY = 52, kCellX = 171, kFanX = 283;

// On USB power a bolt is cut through it, and all of it is yellow while it charges.
void battery(lv_layer_t* l) {
  constexpr float y = kStatusY;
  const uint32_t rgb = g_supply.charging ? panel::hue.warn : g_cell <= 15 && !g_supply.in ? panel::hue.red : panel::hue.accent;
  panel::battery(l, kCellX + 15, y - 0.5f, 1, g_cell, g_supply.in, rgb, panel::hue.frame);
  char t[8];
  snprintf(t, sizeof(t), "%d%%", g_cell);
  pen::text(l, t, &font_m, 211, y + 5.5f, panel::hue.text);
}

// Three arcs, as many lit as the signal is strong.
// Not joined: none lit, and red with a stroke through it unless it is still joining.
void fan(lv_layer_t* l) {
  const bool out = g_air != wlan::State::Joined && g_air != wlan::State::Connecting &&
                   store::num(Num::Carrier) != store::kBle;
  constexpr pen::Pt mid = {kFanX, kStatusY + 8};
  constexpr int kOut[3] = {6, 11, 17}, kWide[3] = {4, 3, 4};
  for (int i = 0; i < 3; i++) {
    const uint32_t rgb = i < g_waves ? panel::hue.accent : out ? panel::hue.red : panel::hue.track.rgb;
    pen::sector(l, kOut[i], kWide[i], -45, 45, rgb, i < g_waves ? 255 : out ? 46 : panel::hue.track.o, 1, mid);
  }
  if (out) pen::line(l, {kFanX - 11, kStatusY - 9}, {kFanX + 11, kStatusY + 10}, 2.4f, panel::hue.red);
}

const lv_area_t kHeadArea = {80, 38, 386, static_cast<int32_t>(kRowTop) - 2};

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
  g_mute.to = -1;
  store::Config c;
  store::get(c);
  strlcpy(g_host, c.host, sizeof(g_host));
  cqlink::wipe(&c, sizeof(c));
  readPower();
  readCfg();
}

void settingsTick() {
  if (g.ms - g_powerAt >= 1000) readPower();
  if (g.ms - g_cfgAt >= (g_mute.to >= 0 ? 100 : 1000)) readCfg();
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
    if (g_press == i) h += static_cast<uint32_t>(g_fill * 32) * 4096u;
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

// Down only from over the list, or from the first head while it stands under
// that: from the rows it means the list, though that has no more above. Sideways
// not from the boxes and the sliders, which a finger there means to use.
bool settingsPulls(float x, float y, bool down) {
  if (down) return y < (g_down < 1 ? kRowTop + g_at[1] : kRowTop);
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
  g_side = k == Kind::Slide ? (x < kCtlMid ? -1 : 1) : 0;
}

bool settingsHeld(uint32_t held, const Hooks& hooks) {
  if (g_press < 0 || g_press >= g_rowN) return false;
  const Row r = g_rows[g_press];
  if (r == Row::Bright && held >= kRepeatAfter && g.ms - g_repeatAt >= kRepeatMs) {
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
  pen::fill(l, 0, 0, 466, 466, panel::hue.frame);
  const lv_area_t whole = l->_clip_area;
  if (pen::narrow(l, kListArea)) {
    for (int i = 0; i < g_rowN; i++) {
      const float y = kRowTop + g_at[i] - g_down;
      if (pen::touches(l, pen::area(61, y, 343, g_at[i + 1] - g_at[i]))) drawRow(l, i, y);
    }
  }
  l->_clip_area = whole;
  if (!pen::touches(l, kHeadArea)) return;
  if (g_cell >= 0) battery(l);
  fan(l);
  if (const char* why = airWord(); *why) pen::text(l, why, &font_s, kC, 75, panel::hue.dim, Al::Mid);
}

}  // namespace hud
