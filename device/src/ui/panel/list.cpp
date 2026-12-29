// Panel view's main screen, in place of hud_main.cpp
// and hud_transfer.cpp: the PC panel's stack of tiles down the middle, the usage
// along the rim at the left, the alerts along it at the right. Sizes are the
// agreed mock's, in the flat pixels of glass.h's layers.
#include <math.h>

#include "../../m0/ui.h"
#include "../../sys/nvs.h"
#include "../../sys/ota.h"
#include "panel.h"

namespace hud {

namespace {

using panel::hue;
using panel::kListW;
using panel::kListX;
using panel::kListY;
using panel::kS;
using pen::Al;
using pen::Sign;

constexpr float kD = static_cast<float>(M_PI) / 180;

// ---- the list, in the PC's units until times kS

constexpr int kHeadUnits = 22, kRowUnits = 42;  // a divider's part, a tile's with its margins
constexpr float kTileW = 8.5f + 16 + 7 + 75.17f + 5, kTileH = 36, kOver = 4.5f;  // kOver: the unread dot's reach
constexpr float kFull = 0.45f * kListW, kMore = kFull / 2;  // a tile pulled open, and each of its two blocks
constexpr uint8_t kLocked = 102;                            // a bin that cannot be used
constexpr uint32_t kEaseMs = 150;
// it takes the dot's reach over the tile's right, and ends short of the alerts
const lv_area_t kColumn = {static_cast<int32_t>(kListX) - 2, 0, static_cast<int32_t>(kListX + 118 * kS), 465};

// ---- the rim

const lv_area_t kGaugeArea = {0, 0, 167, 465};  // as far as a grown one gets
constexpr float kGrownDeg = 40, kStepDeg = 90;    // half of a grown gauge; from one to the next
constexpr uint32_t kGrowMs = 220;
const lv_area_t kNotesArea = {354, 70, 455, 396};
constexpr float kNoteRad = 196, kNoteStep = 13, kNoteSize = 1.75f;
constexpr int kNotesMost = 8;  // one more would stand in the list's column

// ---- over its foot

const lv_area_t kLogArea = {100, 350, 370, 416};
constexpr float kLogFoot = 408;
const lv_area_t kSaidArea = {static_cast<int32_t>(kC) - 120, 336, static_cast<int32_t>(kC) + 120, 412};  // a refusal

// ---- with no chats to show

constexpr uint32_t kJoinMs = 45000, kSyncMs = 20000;  // how long each is waited for before it counts as lost
constexpr uint32_t kTurnMs = 900, kTurnSteps = 24;    // the PC's opening wheel
const lv_area_t kWheelArea = {static_cast<int32_t>(kC) - 22, static_cast<int32_t>(kC) - 44,
                              static_cast<int32_t>(kC) + 22, static_cast<int32_t>(kC)};

enum class Shows : uint8_t { List, Empty, Linking, Away, Arriving };
Shows g_shows = Shows::Linking;
const char* g_lost = "";
bool g_joining = true;  // the WiFi is being joined; else the PC is waited for
float g_turn = panel::kTurnRest;

// ---- while a firmware or a skin arrives: the PC settings' line of a counted step, its
// words over its bar

constexpr uint32_t kSaidMs = 1500;  // how long its end is said
constexpr float kBarW = 220, kBarH = 8, kBarY = kC - 2;
const lv_area_t kBarArea = {static_cast<int32_t>(kC - kBarW / 2) - 2, static_cast<int32_t>(kBarY) - 2,
                            static_cast<int32_t>(kC + kBarW / 2) + 2, static_cast<int32_t>(kBarY) + 40};
enum class Coming : uint8_t { No, Now, Done, Failed };
Coming g_coming = Coming::No;
bool g_firmware = false;
int g_share = 0;  // percent
uint32_t g_endedAt = 0, g_landed = 0;

int64_t g_heard = 0;  // when the PC was last heard, 0: never
int32_t g_heardTz = 0;

// where the list is drawn, which follows g.list by whole pixels
int g_listAt = 0;

struct Swipe {
  uint32_t id;  // of the chat's key, 0: none
  bool held;    // the finger has it
  float x, from, to;  // the pull, 0 or less
  uint32_t at;        // the ease began
};
Swipe g_swipe = {};

uint32_t g_drawn[cqlink::kRows], g_layout, g_gauge, g_notes;
char g_said[cqlink::textSize(cqlink::kSayChars)] = "";  // a refusal of the PC's, "" for none
bool g_saidNew = false;

// Page::Usage: the gauges, grown where they are, 0 to 1
float g_grown = 0, g_grownFrom = 0;
uint32_t g_grownAt = 0;
bool g_grows = false;

uint32_t mixIn(uint32_t h, uint32_t v) { return (h ^ v) * 16777619u; }

// ---- usage

int pctOf(const cqlink::UsageWindow* w) { return w ? constrain(static_cast<int>(w->pct), 0, 100) : 0; }

// How near its limit: by its 5 hours and its week, and with neither by any it has.
int most(const cqlink::Usage& u) {
  int own = -1, any = 0;
  for (int i = 0; i < u.windowCount; i++) {
    const cqlink::UsageWindow& w = u.windows[i];
    any = max(any, pctOf(&w));
    if (!strcasecmp(w.label, "5h") || !strcasecmp(w.label, "week")) own = max(own, pctOf(&w));
  }
  return own < 0 ? any : own;
}

float expShare(const cqlink::Usage& u) {
  if (!u.expReset || u.expLen <= 0 || !g.m.utcMs) return 0;
  return constrain(1 - static_cast<float>(u.expReset - g.m.utcMs) / u.expLen, 0.0f, 1.0f);
}

// by its own severity or its pace, as the PC's gauge: plain is cyan, figures not read again are grey
uint32_t fillOf(const cqlink::Usage& u, const cqlink::UsageWindow& w) { return panel::barTone(u, w); }

// expShare() in the steps gaugeLook() tells apart: what is drawn is what was looked at
int expStep(const cqlink::Usage& u) { return static_cast<int>(expShare(u) * 200); }

// ---- the gauge at the rim

// One stands there, the provider nearest its limit, as Character view's; the
// others come in beside it only while it is grown.
constexpr float kRest0 = 277, kRest1 = 323;
// the provider of the one that is grown: it stays when the order changes
char g_gaugeOf[sizeof(cqlink::Usage::provider)] = "";

// Beside a grown gauge, about 9 o'clock: its provider, and each window's percent over
// its name and what is left of it.
void figures(lv_layer_t* l, const cqlink::Usage& u, uint8_t o) {
  constexpr float x = 91, room = kListX - 5 - x;
  constexpr int kEach = 37;
  char t[40], label[sizeof(u.windows[0].label) + 12];
  strlcpy(t, u.provider, sizeof(t));
  if (*t >= 'a' && *t <= 'z') *t -= 32;
  float y = kC + 7 - (u.windowCount * kEach) / 2.0f;
  pen::text(l, t, pen::width(&font_m, t) <= room ? &font_m : &font_s, x, y, u.old ? hue.faint : hue.text, Al::Left, o);
  for (int i = 0; i < u.windowCount; i++) {
    const cqlink::UsageWindow& w = u.windows[i];
    const uint32_t bar = fillOf(u, w);
    snprintf(t, sizeof(t), "%d%%", pctOf(&w));
    y += 20;
    pen::text(l, t, &font_m, x, y, bar == hue.accent ? hue.text : bar, Al::Left, o);
    pen::text(l, t, &font_m, x + 1, y, bar == hue.accent ? hue.text : bar, Al::Left, o);
    strlcpy(label, w.label, sizeof(label));
    if (w.reset > g.m.utcMs && g.m.utcMs) {
      char left[12];
      spanText(w.reset - g.m.utcMs, true, left, sizeof(left));
      snprintf(label, sizeof(label), "%s %s", w.label, left);
      if (pen::width(&font_s, label) > room) strlcpy(label, i ? w.label : left, sizeof(label));
    }
    y += kEach - 20;
    pen::text(l, label, &font_s, x, y - 1, w.limited ? hue.red : hue.dim, Al::Left, o);
  }
}

void gauges(lv_layer_t* l) {
  const lv_area_t whole = l->_clip_area;
  if (!pen::narrow(l, kGaugeArea)) return;
  const int n = snap().usageCount;
  const float k = pen::ease(g_grown);
  for (int i = 0; i < n; i++) {
    const cqlink::Usage& u = snap().usage[usageOrder(i)];
    // the first stands at the top, so the next one comes from below
    const float off = i - g.usage, mid = 270 - off * kStepDeg, away = fabsf(off);
    const float seen = away <= 1 ? 1 - 0.55f * away : max(0.0f, 0.45f - (away - 1));
    const uint8_t o = lroundf(255 * pen::mix(i ? 0 : 1, seen, k));
    if (!o) continue;
    const float d0 = pen::mix(kRest0, mid - kGrownDeg, k), d1 = pen::mix(kRest1, mid + kGrownDeg, k);
    const uint8_t track = hue.track.o * o / 255;
    if (u.expReset && u.expLen > 0) {
      const int r = lroundf(pen::mix(207, 212, k)), wide = lroundf(pen::mix(5, 8, k));
      pen::sector(l, r, wide, d0, d1, hue.track.rgb, track);
      pen::sector(l, r, wide, d0, d0 + (d1 - d0) * expStep(u) / 200, u.old ? hue.faint : hue.exp, o);
    }
    for (int w = 0; w < u.windowCount; w++) {
      // two rings are the mock's; three are thinner and share the same room
      const bool three = u.windowCount > 2;
      const float r = three ? pen::mix(194.25f - w * 8.5f, 193 - w * 12.5f, k)
                            : w ? pen::mix(178.5f, 172, k) : pen::mix(192.5f, 190.5f, k);
      const float wide = three ? pen::mix(5.5f, 9.5f, k) : pen::mix(w ? 8 : 9, w ? 14 : 16, k);
      const float cap = wide / 2 / r / kD;
      const float share = pctOf(&u.windows[w]) / 100.0f;
      panel::band(l, r, wide, d0, d1, hue.track.rgb, track);
      if (share > 0) {
        panel::band(l, r, wide, d0, d0 + 2 * cap + (d1 - d0 - 2 * cap) * share, fillOf(u, u.windows[w]), o);
      }
    }
    // the letters stand at its foot, and go as its whole name comes
    if (const float v = 1 - k * max(0.0f, 1 - 2 * away); v > 0) {
      const pen::Pt at = pen::at(pen::mix(191, 184, k), d0 - 5.5f);
      const uint32_t rgb = u.old ? hue.faint : hue.dim;
      pen::text(l, panel::letter(u), &font_m, at.x, at.y + 6.5f, rgb, Al::Mid, o * v);
      pen::text(l, panel::letter(u), &font_m, at.x + 1, at.y + 6.5f, rgb, Al::Mid, o * v);
    }
    if (k > 0.5f && away < 0.4f) figures(l, u, 255 * (2 * k - 1) * (1 - 2.5f * away));
  }
  l->_clip_area = whole;
}

uint32_t gaugeLook() {
  uint32_t h = snap().usageCount;
  // at rest only the first is drawn
  for (int i = 0; i < (g_grown > 0 ? snap().usageCount : min<int>(snap().usageCount, 1)); i++) {
    const cqlink::Usage& u = snap().usage[usageOrder(i)];
    h = mixIn(mixIn(h, kit::idOf(u.provider)), u.old + 2 * u.windowCount);
    for (int w = 0; w < u.windowCount; w++) {
      h = mixIn(mixIn(h, pctOf(&u.windows[w]) + 256 * u.windows[w].limited), fillOf(u, u.windows[w]));
    }
    h = mixIn(h, expStep(u));
    h = mixIn(h, u.expReset && u.expLen > 0);
  }
  if (g_grown > 0) h = mixIn(mixIn(mixIn(h, lroundf(g_grown * 500)), lroundf(g.usage * 500)), g.m.utcMs / 60000);
  return h;
}

void growTick() {
  const bool to = g.page == Page::Usage;
  if (to != g_grows) {
    g_grows = to;
    g_grownFrom = g_grown;
    g_grownAt = g.ms;
  }
  const float k = g.anim ? min(1.0f, (g.ms - g_grownAt) / static_cast<float>(kGrowMs)) : 1;
  g_grown = pen::mix(g_grownFrom, to, k);
}

// a new 5 hours has begun for one of them: the log says so
void windowsTick() {
  static struct {
    uint32_t id;
    int64_t to;
  } was[cqlink::kProviders];
  const int64_t now = g.m.utcMs;
  if (!now) return;
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[i];
    const uint32_t id = kit::idOf(u.provider);
    const int64_t to = u.expReset > now ? u.expReset : 0;
    if (was[i].id == id && windowCame(was[i].to, to, now)) {
      char name[24];
      providerName(u, name, sizeof(name));
      logLine(windowVerb(u), name);
    }
    was[i] = {id, to};
  }
}

// ---- alerts

float noteDeg(int i, int n) { return 90 + (i - (n - 1) / 2.0f) * kNoteStep; }

void notes(lv_layer_t* l) {
  kit::Alert all[kit::kAlertMost];
  const int n = min(kit::alerts(snap(), cards(), all), kNotesMost);
  for (int i = 0; i < n; i++) {
    const pen::Pt at = pen::at(kNoteRad, noteDeg(i, n));
    panel::Glyph shape;
    uint32_t rgb;
    panel::signFor(all[i], shape, rgb);
    panel::glyph(l, shape, at.x, at.y, kNoteSize, rgb);
  }
}

uint32_t notesLook() {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  uint32_t h = n;
  for (int i = 0; i < n; i++) {
    panel::Glyph shape;
    uint32_t rgb;
    panel::signFor(all[i], shape, rgb);
    h = mixIn(mixIn(h, all[i].id), rgb + static_cast<uint32_t>(shape));
  }
  return h;
}

// ---- the tiles

// Calls each(i, head, top) for every chat, `head`: a divider stands over it, `top`: its
// tile's, in the PC's units from the list's. The height of them all.
template <class F>
int walk(F each) {
  int q = 0;
  for (int i = 0; i < chats(); i++) {
    const bool head = !i || strcmp(snap().rows[i].project, snap().rows[i - 1].project);
    if (head) q += kHeadUnits;
    each(i, head, q + 3);
    q += kRowUnits;
  }
  return q;
}

float tileY(int top) { return kListY - g_listAt + top * kS; }

lv_area_t tileArea(float y) {
  return {kColumn.x1, static_cast<int32_t>(y - kOver * kS) - 1, kColumn.x2, static_cast<int32_t>(y + kTileH * kS) + 1};
}

float pullOf(uint32_t id) { return g_swipe.id == id ? g_swipe.x : 0; }

// divider(): the project in capitals and a hairline on to the list's edge; `y`
// is the top of its text's box
void divider(lv_layer_t* l, const char* project, float y) {
  char name[sizeof(cqlink::Row::project)], line[sizeof(cqlink::Row::project) + 8];
  while (*project == ' ') project++;
  strlcpy(name, *project ? project : "OTHER", sizeof(name));
  for (char* p = name; *p; p++) {
    const uint8_t c = *p;
    if (c >= 'a' && c <= 'z') {
      *p -= 32;
    } else if (c == 0xC3) {  // Latin-1's small letters in UTF-8: C3 A0..BE, but for the division sign
      const uint8_t d = p[1];
      if (d >= 0xA0 && d <= 0xBE && d != 0xB7) p[1] -= 32;
    }
  }
  uint16_t at;
  if (!pen::wrap(&font_m, name, static_cast<int>(94 * kS), 1, line, sizeof(line), &at)) return;
  pen::text(l, line + at, &font_m, kListX, y + 7.5f * kS + 6.5f, hue.faint);
  const float x = kListX + pen::width(&font_m, line + at) + 6 * kS;
  pen::fill(l, x, y + 7 * kS, kListX + kListW - x, kS, hue.edge.rgb, hue.edge.o);
}

// tile_mark() in native/overlay/src/art.rs, on its 14 x 12 grid; x, y: its box's
void mark(lv_layer_t* l, const cqlink::Row& r, float x, float y, uint32_t rgb) {
  const float k = 16.0f / 14 * kS, wide = 1.3f;
  y += (14 - 12 * 16.0f / 14) / 2 * kS;
  const bool round = !*r.mark && strcmp(r.kind, "session");
  if (round) panel::rrLine(l, x + 2.4f * k, y + 1.4f * k, 9.2f * k, 9.2f * k, 4.6f * k, wide * k, rgb);
  else panel::rrLine(l, x + 0.75f * k, y + 0.75f * k, 12.5f * k, 10.5f * k, 2 * k, wide * k, rgb);
  if (!strcmp(r.mark, "panel")) panel::path(l, "M0.9,3.7 H13.1", x, y, k, wide, rgb);
  if (!strcmp(r.mark, "term")) panel::path(l, "M3.3,3.9 L5.4,6 L3.3,8.1 M7.2,8.3 H10.8", x, y, k, wide, rgb);
  if (!strcmp(r.mark, "run")) {
    const pen::Pt p[3] = {{x + 5.2f * k, y + 3.3f * k}, {x + 9.6f * k, y + 6 * k}, {x + 5.2f * k, y + 8.7f * k}};
    pen::poly(l, p, 3, rgb);
    panel::path(l, "M5.2,3.3 L9.6,6 L5.2,8.7 Z", x, y, k, wide, rgb);
  }
  if (round && !strcmp(r.status, "running")) {
    const pen::Pt p[3] = {{x + 5.9f * k, y + 4.1f * k}, {x + 8.9f * k, y + 6 * k}, {x + 5.9f * k, y + 7.9f * k}};
    pen::poly(l, p, 3, rgb);
  }
}

uint8_t washOf(const char* status) {
  if (!strcmp(status, "waiting") || !strcmp(status, "needs-input") || !strcmp(status, "cutoff")) return hue.washNeed;
  return !strcmp(status, "busy") || !strcmp(status, "running") ? hue.washWork : 0;
}

// What a tile pulled aside uncovers: the grey block with three dots beside it,
// the red one with the bin outermost. As swipe_ground() in the PC's hud.rs while
// the red is narrower than at full: the bin keeps its place and is cut.
void ground(lv_layer_t* l, float y, float pull, bool can) {
  const float right = kListX + kListW, h = kTileH * kS, k = 0.24f * 6 * kS, red = pull - kMore;
  const uint8_t o = can ? 255 : kLocked;
  if (red > 0) pen::fill(l, right - red, y, red, h, hue.bin, o);
  pen::fill(l, right - pull, y, min(kMore, pull), h, hue.grey);
  const float gx = right - pull + kMore / 2 - 5 * k;
  for (const float dot : {2.0f, 5.0f, 8.0f}) pen::disc(l, gx + dot * k, y + h / 2, 1.1f * k, hue.ink);
  if (red <= 0) return;
  const lv_area_t was = l->_clip_area;
  if (!pen::narrow(l, {static_cast<int32_t>(lroundf(right - red)), was.y1, was.x2, was.y2})) return;
  const float cx = red >= kMore ? right - red / 2 : right - pull + 1.5f * kMore;
  panel::path(l,
              "M1.5,2.5 H8.5 M3.75,2.5 V1.25 H6.25 V2.5 M2.5,2.5 V8.5 Q2.5,9.5 3.5,9.5 H6.5 Q7.5,9.5 7.5,8.5 V2.5 "
              "M4.25,4.5 V7.5 M5.75,4.5 V7.5",
              cx - 5 * k, y + h / 2 - 5.375f * k, k, 1.2f / (0.24f * 6), hue.ink, o);
  l->_clip_area = was;
}

// tile(): x, y its slot's corner, `dx` how far it is pulled, 0 or less
void tile(lv_layer_t* l, const cqlink::Row& r, float x, float y, float dx) {
  const lv_area_t was = l->_clip_area;
  const uint32_t rgb = panel::tone(r);
  if (dx < 0) {
    const lv_area_t slot = {static_cast<int32_t>(lroundf(x)), static_cast<int32_t>(lroundf(y - kOver * kS)),
                            static_cast<int32_t>(lroundf(x + kListW)) - 1, static_cast<int32_t>(lroundf(y + kTileH * kS)) - 1};
    if (!pen::narrow(l, slot)) return;
    ground(l, y, -dx, panel::canDelete(r));
    x += dx;
    panel::rrFill(l, x, y, kTileW * kS, kTileH * kS, 6.75f * kS, hue.frame);
  }
  const float bx = x + 0.75f * kS, by = y + 0.75f * kS, bw = (kTileW - 1.5f) * kS, bh = (kTileH - 1.5f) * kS;
  panel::rrFill(l, bx, by, bw, bh, 6 * kS, hue.frame, 204);
  if (const uint8_t wash = washOf(r.status)) panel::rrFill(l, bx, by, bw, bh, 6 * kS, rgb, wash);
  const bool queued = !strcmp(r.status, "queued");
  panel::rrLine(l, bx, by, bw, bh, 6 * kS, 1.5f * kS, rgb, 255, queued ? 3 * kS : 0, queued ? 2.25f * kS : 0);
  mark(l, r, x + 8.5f * kS, y + 11 * kS, rgb);
  char t[12];
  clockOf(r, t, sizeof(t));
  panel::segments(l, t, x + 31.5f * kS, y + 4.5f * kS, kS, rgb);
  // the corner's one place: a quiet chat's hollow ring, and the unread dot waits
  if (r.quiet || r.unread) {
    const float cx = x + (kTileW - 2) * kS, cy = y + 2 * kS;
    pen::disc(l, cx, cy, 6.5f * kS, r.quiet ? hue.amber : hue.frame);
    pen::disc(l, cx, cy, (r.quiet ? 4 : 4.5f) * kS, r.quiet ? hue.frame : hue.accent);
  }
  l->_clip_area = was;
}

void list(lv_layer_t* l) {
  const lv_area_t whole = l->_clip_area;
  if (!pen::narrow(l, kColumn)) return;
  walk([&](int i, bool head, int top) {
    const cqlink::Row& r = snap().rows[i];
    const float y = tileY(top);
    // its box is 15 high, 19 over the tile
    const float hy = y - (3 + kHeadUnits - 6) * kS;
    if (head && pen::touches(l, pen::area(kListX, hy - 4, kListW, 15 * kS + 8))) divider(l, r.project, hy);
    if (pen::touches(l, tileArea(y))) tile(l, r, kListX, y, pullOf(kit::idOf(r.key)));
  });
  l->_clip_area = whole;
}

// ---- the states with no list

void linking(lv_layer_t* l) {
  if (pen::touches(l, kWheelArea)) panel::wheel(l, kC, kC - 22, 17, 3.4f, g_turn, hue.accent);
  pen::text(l, g_joining ? "connecting to WiFi" : "syncing with PC", &font_m, kC, kC + 30, hue.text, Al::Mid);
}

void away(lv_layer_t* l) {
  panel::glyph(l, panel::Glyph::Error, kC, kC - 24, 3, hue.red);
  panel::bold(l, g_lost, &font_s, kC, kC + 22, hue.red, Al::Mid);
  if (!g_heard) return;
  char hm[8], line[32];
  kit::clockText(hm, sizeof(hm), g_heard, g_heardTz);
  snprintf(line, sizeof(line), "last heard at %s", hm);
  pen::text(l, line, &font_s, kC, kC + 46, hue.dim, Al::Mid);
}

void arriving(lv_layer_t* l) {
  const bool failed = g_coming == Coming::Failed, done = g_coming == Coming::Done;
  char t[32];
  snprintf(t, sizeof(t), "%s %s", g_firmware ? "firmware" : "skin", failed ? "not installed" : done ? "installed" : "arriving");
  pen::text(l, t, &font_m, kC, kBarY - 16, failed ? hue.red : hue.text, Al::Mid);
  const float x = kC - kBarW / 2;
  panel::rrFill(l, x, kBarY, kBarW, kBarH, kBarH / 2, hue.track.rgb, hue.track.o);
  const float w = kBarW * g_share / 100;
  if (w > 0) panel::rrFill(l, x, kBarY, max(w, kBarH), kBarH, kBarH / 2, failed ? hue.red : hue.accent);
  snprintf(t, sizeof(t), "%d%%", g_share);
  pen::text(l, t, &font_m, kC, kBarY + 32, hue.dim, Al::Mid);
}

// which of the five the main screen is; another one is drawn whole
void showsSync() {
  const Shows now = g_coming != Coming::No ? Shows::Arriving : g.m.linked ? (chats() ? Shows::List : Shows::Empty) : *g_lost ? Shows::Away : Shows::Linking;
  if (now == g_shows) return;
  g_shows = now;
  memset(g_drawn, 0, sizeof(g_drawn));
  glass::dirty(glass::Base);
}

// ---- what moves

// It is moved by whole pixels, and only what comes in is drawn.
void scrollList() {
  const int at = lroundf(g.list);
  if (at == g_listAt) return;
  if (g_shows == Shows::List) {
    // what stands still over the list, a slide would take along
    if (*g_said || g_saidNew || logOn()) glass::dirty(glass::Base, kColumn);
    else glass::slide(glass::Base, kColumn, g_listAt - at);
    glass::still();
  }
  g_listAt = at;
}

void swipeEase() {
  if (!g_swipe.id || g_swipe.held) return;
  if (g_swipe.x != g_swipe.to) {
    const float k = g.anim ? (g.ms - g_swipe.at) / static_cast<float>(kEaseMs) : 1;
    g_swipe.x = k >= 1 ? g_swipe.to : pen::mix(g_swipe.from, g_swipe.to, pen::ease(k));
  }
  if (!g_swipe.x && !g_swipe.to) g_swipe = {};
}

// lifted or shut: on its way to `to`
void settle(float to) {
  g_swipe.held = false;
  g_swipe.from = g_swipe.x;
  g_swipe.to = to;
  g_swipe.at = g.ms;
  if (!g.anim) g_swipe.x = to;
}

// the tiles that look different from what is drawn
void tilesTick() {
  uint32_t shape = chats() + 1;
  walk([&](int i, bool head, int) { shape = mixIn(shape, head ? kit::idOf(snap().rows[i].project) : 1); });
  if (shape != g_layout) {
    g_layout = shape;
    glass::dirty(glass::Base, kColumn);
  }
  walk([&](int i, bool, int top) {
    const float y = tileY(top);
    if (y - kOver * kS > 466 || y + kTileH * kS < 0) {
      g_drawn[i] = 0;
      return;
    }
    const cqlink::Row& r = snap().rows[i];
    const uint32_t id = kit::idOf(r.key);
    char t[12];
    clockOf(r, t, sizeof(t));
    uint32_t h = mixIn(mixIn(id, kit::idOf(r.status)), kit::idOf(r.mark));
    h = mixIn(mixIn(h, kit::idOf(r.kind)), kit::idOf(t));
    const float pull = pullOf(id);
    h = mixIn(h, r.unread + 2 * panel::canDelete(r) + 4 * r.quiet);
    h = mixIn(h, 2 * static_cast<uint32_t>(lroundf(-pull)) + (pull < 0));  // under half a pixel is pulled too
    if (h == g_drawn[i]) return;
    const bool fresh = !g_drawn[i];  // it has come in, or all is drawn anew: painted as it comes
    g_drawn[i] = h;
    if (fresh) return;
    glass::dirty(glass::Base, tileArea(y));
    if (pull) glass::still();
  });
}

// the refusal, over the foot of the list for as long as screens.cpp gives it
void refusal(lv_layer_t* l) {
  char line[sizeof(g_said) + 16];
  uint16_t at[3];
  const int n = pen::wrap(&font_m, g_said, 214, 3, line, sizeof(line), at);
  int w = 0;
  for (int i = 0; i < n; i++) w = max(w, pen::width(&font_m, line + at[i]));
  const float x = kC - w / 2.0f - 10, y = 400 - (n - 1) * 21 - 20;
  panel::rrFill(l, x, y, w + 20, n * 21 + 8, 6, hue.frame);
  panel::rrLine(l, x, y, w + 20, n * 21 + 8, 6, 1.5f, hue.red);
  for (int i = 0; i < n; i++) pen::text(l, line + at[i], &font_m, kC, y + 20 + i * 21, hue.red, Al::Mid);
}

}  // namespace

// ---- shared (hud_in.h)

void say(const char* text) {
  if (!strncmp(g_said, text, sizeof(g_said) - 1)) return;
  strlcpy(g_said, text, sizeof(g_said));
  g_saidNew = true;  // marked by mainTick(), after its slides
}

pen::Sign signOf(const cqlink::Row& r) {
  static const struct {
    const char* word;
    Sign sign;
  } kSigns[] = {{"need", Sign::Need}, {"unread", Sign::Unread}, {"work", Sign::Work},
                {"done", Sign::Done}, {"cut", Sign::Cut},       {"queue", Sign::Queue}};
  for (const auto& k : kSigns) {
    if (!strcmp(r.sign, k.word)) return k.sign;
  }
  return Sign::Done;
}

// format_row_clock() in native/overlay/src/model.rs: days from 24 hours on, and one
// that counts down says the minute it is in
void spanText(int64_t ms, bool down, char* out, size_t cap) {
  const long min = static_cast<long>((ms / 1000 + (down ? 59 : 0)) / 60);
  if (min >= 1440) snprintf(out, cap, "%ldd%02ld", ::min(min / 1440, 99L), min / 60 % 24);
  else snprintf(out, cap, "%ldh%02ld", min / 60, min % 60);
}

void clockOf(const cqlink::Row& r, char* out, size_t cap) {
  out[0] = 0;
  const int64_t now = g.m.utcMs;
  if (!now) return;
  if (r.clockTo > now) {
    char t[12];
    spanText(r.clockTo - now, true, t, sizeof(t));
    snprintf(out, cap, "%s%s", isdigit(t[1]) ? "" : "-", t);  // two digits leave it no room, as on the PC
  } else if (r.clockFrom && r.clockFrom <= now) {
    spanText(now - r.clockFrom, false, out, cap);
  }
}

void providerName(const cqlink::Usage& u, char* out, size_t cap) {
  strlcpy(out, u.provider, cap);
  for (char* p = out; *p; p++) *p = toupper(*p);
}

int usageOrder(int i) {
  int at[cqlink::kProviders];
  const int n = snap().usageCount;
  for (int k = 0; k < n; k++) {
    int j = k;
    for (; j > 0 && most(snap().usage[at[j - 1]]) < most(snap().usage[k]); j--) at[j] = at[j - 1];
    at[j] = k;
  }
  return i < n ? at[i] : 0;
}

bool limitedAt(int p) {
  if (p >= snap().usageCount) return false;
  const cqlink::Usage& u = snap().usage[p];
  for (int i = 0; i < u.windowCount; i++) {
    if (u.windows[i].limited) return true;
  }
  return false;
}

const cqlink::UsageWindow* resetOf(const cqlink::Usage& u) {
  // reset_window() in native/overlay/src/clock.rs, as the PC sends it
  if (u.back >= 0 && u.back < u.windowCount && u.windows[u.back].reset > g.m.utcMs) return &u.windows[u.back];
  const cqlink::UsageWindow* next = nullptr;
  for (int i = 0; i < u.windowCount; i++) {
    const cqlink::UsageWindow& w = u.windows[i];
    if (w.limited) return &w;  // no reset ahead is known, or an overlay before `back`
    if (w.reset > g.m.utcMs && (!next || w.reset < next->reset)) next = &w;
  }
  return next;
}

// ---- the main screen

// it gives way to a refusal, and is about chats and usage that are there
static bool logSeen() { return logOn() && !*g_said && (g_shows == Shows::List || g_shows == Shows::Empty); }

void mainSnap() {
  for (int i = 0; i < snap().usageCount; i++) {
    if (g.page != Page::Usage || ui::touching() || strcmp(snap().usage[usageOrder(i)].provider, g_gaugeOf)) continue;
    g.usage += i - g.usageAt;
    g.usageAt = i;
    break;
  }
  if (!g_swipe.id) return;
  for (int i = 0; i < chats(); i++) {
    if (kit::idOf(snap().rows[i].key) == g_swipe.id) return;
  }
  g_swipe = {};
}

void mainTick() {
  swipeEase();
  showsSync();
  // before anything is marked: what is marked before a slide would be drawn where it was
  scrollList();
  if (g.usageAt < snap().usageCount) {
    strlcpy(g_gaugeOf, snap().usage[usageOrder(g.usageAt)].provider, sizeof(g_gaugeOf));
  }
  growTick();
  windowsTick();
  if (g_shows == Shows::List) tilesTick();
  if (g_saidNew) {
    g_saidNew = false;
    glass::dirty(glass::Base, kSaidArea);
  }

  uint32_t h = gaugeLook();
  if (h != g_gauge) {
    g_gauge = h;
    glass::dirty(glass::Base, kGaugeArea);
  }
  h = notesLook();
  if (h != g_notes) {
    g_notes = h;
    glass::dirty(glass::Base, kNotesArea);
  }
  logTick(logSeen(), kLogArea);
}

void drawMain(lv_layer_t* l) {
  if (g_shows == Shows::Away) return away(l);
  if (g_shows == Shows::Linking) return linking(l);
  if (g_shows == Shows::Arriving) return arriving(l);
  gauges(l);
  if (pen::touches(l, kNotesArea)) notes(l);
  if (g_shows == Shows::Empty) pen::text(l, "no chats open", &font_m, kC + 22, kC + 6, hue.faint, Al::Mid);
  else list(l);
  if (*g_said && pen::touches(l, kSaidArea)) refusal(l);
  if (logSeen() && pen::touches(l, kLogArea)) logDraw(l, kLogFoot, hue.accent, hue.frame);
}

float listIn(float px) {
  const int high = walk([](int, bool, int) {});
  // from the first divider in the middle, where the glass is widest, to the last tile there
  const float most = roundf(max(0.0f, kListY + (high - 3 - kTileH / 2) * kS - kC));
  const float least = high ? roundf(kListY + (3 + kHeadUnits - 19 + 7.5f) * kS - kC) : 0;
  return constrain(px, least, most);
}

float rimX(float y) {
  const float d = fabsf(y - kC) + 7;
  return kC + sqrtf(max(0.0f, 213 * 213 - d * d)) - 2;
}

// ---- the link and what arrives over it (hud_transfer.cpp's part)

// `landed` counts the skins taken in: one more as the bar ends says that it was not
// broken off. A firmware's end is followed by the restart.
static void comingTick(uint32_t landed) {
  const int now = g.v->receiving;
  const Coming was = g_coming;
  const int share = g_share;
  if (now >= 0) {
    if (was != Coming::Now) g_firmware = ota::receiving();
    g_coming = Coming::Now;
    g_share = min(now, 100);
  } else if (was == Coming::Now) {
    const bool good = g_firmware ? g_share >= 100 : landed != g_landed;
    g_coming = good ? Coming::Done : Coming::Failed;
    if (good) g_share = 100;
    g_endedAt = g.ms;
  } else if (was != Coming::No && g.ms - g_endedAt >= kSaidMs) {
    g_coming = Coming::No;
  }
  if (g_coming != Coming::Now) g_landed = landed;
  if (g_coming == Coming::No) return;
  if (g_coming != was) glass::dirty(glass::Base);
  else if (g_share != share) glass::dirty(glass::Base, kBarArea);
}

// linkNow() of hud_transfer.cpp: whether the PC is waited for or lost, and why.
void transferTick(uint32_t landed, wlan::State air) {
  comingTick(landed);
  static int was = -1;
  static uint32_t since = 0, turned = 0;
  const char* const lost = g_lost;
  const bool joining = g_joining;
  g_lost = "";
  if (g.m.linked) {
    was = -1;
    if (g.m.utcMs) g_heard = g.m.utcMs, g_heardTz = g.m.tz;
  } else {
    const bool stopped = g.v->up && g.v->haveSnap && g.v->stale;
    const int now = stopped ? 99 : static_cast<int>(air);
    if (now != was) since = g.ms;
    was = now;
    const uint32_t waited = g.ms - since;
    g_joining = false;
    if (stopped) g_lost = "OVERLAY NOT ANSWERING";
    else if (store::num(store::Num::Carrier) == store::kBle) {  // no WiFi on purpose
      if (waited >= kJoinMs) g_lost = "PC AWAY";
    } else switch (air) {
      case wlan::State::Connecting:
        if (waited >= kJoinMs) g_lost = "WIFI NOT ANSWERING";
        else g_joining = true;
        break;
      case wlan::State::Joined:
        if (waited >= kSyncMs) g_lost = "PC AWAY";
        break;
      case wlan::State::None: g_lost = "NO WIFI SET"; break;
      case wlan::State::WrongPassword: g_lost = "WIFI: WRONG PASSWORD"; break;
      case wlan::State::NoNetwork: g_lost = "WIFI NOT FOUND"; break;
      case wlan::State::NoAddress: g_lost = "WIFI: NO ADDRESS"; break;
    }
  }
  showsSync();
  if (g_shows == Shows::Away && lost != g_lost) glass::dirty(glass::Base);
  if (g_shows != Shows::Linking) return;
  if (joining != g_joining) glass::dirty(glass::Base);
  const uint32_t step = g.anim ? g.ms % kTurnMs * kTurnSteps / kTurnMs : 0;
  if (step != turned) {
    turned = step;
    g_turn = fmodf(panel::kTurnRest + static_cast<float>(step) / kTurnSteps, 1);
    glass::dirty(glass::Base, kWheelArea);
  }
}

const char* linkLost() { return g_lost; }
bool transferOn() { return g_shows == Shows::Arriving; }
bool taking() { return transferOn(); }

// ---- what the other files of this folder ask (panel.h)

namespace panel {

void signFor(const kit::Alert& a, Glyph& shape, uint32_t& rgb) {
  shape = Glyph::Warn;
  rgb = hue.warn;
  switch (a.kind) {
    case kit::AlertKind::Ask: rgb = hue.red; break;
    case kit::AlertKind::Reload:
      shape = Glyph::Info;
      rgb = hue.dim;
      break;
    case kit::AlertKind::Note:
      if (!strcmp(snap().notes[a.index].tone, "error")) {
        shape = Glyph::Error;
        rgb = hue.red;
      }
      break;
    default: break;
  }
}

void listTo(float px) {
  g.list = px;
  scrollList();
}

bool onList(float x, float) { return g_shows == Shows::List && x >= kListX && x <= kListX + kListW; }

Part partAt(float x, float y, int& row) {
  row = -1;
  if (!onList(x, y)) return Part::None;
  walk([&](int i, bool, int top) {
    const float from = tileY(top) - 3 * kS;
    if (y >= from && y < from + kRowUnits * kS) row = i;
  });
  if (row < 0) return Part::None;
  const float pull = -pullOf(kit::idOf(snap().rows[row].key)), right = kListX + kListW;
  if (pull > kMore && x >= right - (pull - kMore)) return Part::Bin;
  return pull > 0 && x >= right - pull ? Part::Menu : Part::Tile;
}

bool onGauges(float x, float y) {
  if (!snap().usageCount || (g_shows != Shows::List && g_shows != Shows::Empty) || x >= kListX) return false;
  if (g.page == Page::Usage) return true;
  const float dx = x - kC, dy = y - kC;
  if (hypotf(dx, dy) < 150) return false;
  const float deg = fmodf(atan2f(dx, -dy) / kD + 360, 360);
  return deg >= 265 && deg <= 332;
}

bool onNotes(float x, float y) {
  if ((g_shows != Shows::List && g_shows != Shows::Empty) || x <= kListX + kListW) return false;
  return y >= kNotesArea.y1 && y <= kNotesArea.y2;  // with none there too: the page says so
}

void swipeTo(int row, float px) {
  if (!isChat(row)) return;
  const uint32_t id = kit::idOf(snap().rows[row].key);
  if (g_swipe.id != id) g_swipe = {id, true, 0, 0, 0, 0};  // the one that was open shuts
  g_swipe.held = true;
  g_swipe.x = constrain(px, -kFull, 0.0f);
}

void swipeLet() {
  if (g_swipe.id && g_swipe.held) settle(-g_swipe.x > kFull / 2 ? -kFull : 0);
}

void swipeShut() {
  if (g_swipe.id && (g_swipe.held || g_swipe.to)) settle(0);
}

bool swipeOpen() { return g_swipe.id && (g_swipe.held || g_swipe.to < 0); }

bool canDelete(const cqlink::Row& r) { return r.acts & cqlink::kActDelete; }

bool linkLost() { return g_shows == Shows::Away; }

}  // namespace panel
}  // namespace hud
