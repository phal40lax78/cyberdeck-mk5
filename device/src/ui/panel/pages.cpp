// All the usage and the alerts as Panel view has them, in place of hud_menu.cpp's two
// pages: the PC's usage card for each provider and its notice card for each alert, in
// a column that scrolls.
#include <math.h>

#include "../../link/mem.h"
#include "../../m0/ui.h"
#include "../alert.h"
#include "panel.h"

namespace hud {

namespace {

using panel::hue;
using pen::Al;

// A card is as wide as the round glass has room for from kTop to kFoot: scrolled to
// either end, the card there is whole.
constexpr int kCardX = 75, kCardW = 316, kPad = 14, kApart = 10, kTop = 92, kFoot = 374;
constexpr int kIn = kCardX + kPad, kEnd = kCardX + kCardW - kPad;  // what a card's words lie between
constexpr float kRound = 12, kLine = 1.6f;
constexpr uint8_t kBorder = 170;  // of hue.accent
const lv_area_t kColumn = {kCardX - 2, 0, kCardX + kCardW + 2, 465};

uint32_t mixIn(uint32_t h, uint32_t v) { return (h ^ v) * 16777619u; }

// ---- the column, scrolled as the settings' list is

int g_high = 0;                             // of all its cards
float g_by = 0, g_byHeld = 0, g_byTo = 0;  // scrolled, in whole pixels
float g_speed = 0, g_lastDy = 0;            // pixels a second
uint32_t g_movedAt = 0;
bool g_caught = false;  // a finger stopped it: that is no tap

float byMost() { return max(0, g_high - (kFoot - kTop)); }

// the first card's top on the glass: where they all fit they stand in the middle
int topNow() { return g_high <= kFoot - kTop ? static_cast<int>(kC) - g_high / 2 : kTop - static_cast<int>(g_by); }

void scrollTo(float to) {
  to = roundf(constrain(to, 0.0f, byMost()));
  if (to == g_by) return;
  const int up = static_cast<int>(to - g_by);
  g_by = to;
  glass::slide(glass::Over, kColumn, -up);
}

// once a pass: on to where it was thrown
void coast() {
  static uint32_t at = 0;
  const float gone = min<uint32_t>(g.ms - at, 100) / 33.0f;
  at = g.ms;
  if (g_by == g_byTo) return;
  const float to = g_by + (g_byTo - g_by) * (1 - powf(0.8f, gone));
  // a pixel at least, or a short pass would round to where it stands
  scrollTo(fabsf(to - g_by) < 1 ? g_by + (g_byTo > g_by ? 1 : -1) : to);
}

// the cards are others: not past their end
void fit() {
  g_by = min(g_by, byMost());
  g_byTo = min(g_byTo, byMost());
  g_byHeld = min(g_byHeld, byMost());
}

void fromTop() {
  g_by = g_byTo = g_byHeld = 0;
  g_caught = false;
}

void card(lv_layer_t* l, int y, int h) { panel::rrLine(l, kCardX, y, kCardW, h, kRound, kLine, hue.accent, kBorder); }

// ---- the usage: the PC's card (usage() in native/overlay/src/card.rs)

constexpr int kNameHigh = 36, kRowHigh = 25, kUsageFoot = 8, kLabelMost = 80, kGap = 10, kMarkWide = 16;

int highOf(const cqlink::Usage& u) { return kNameHigh + u.windowCount * kRowHigh + kUsageFoot; }

// a model's week goes by the model's name, as on the PC
void labelOf(const cqlink::UsageWindow& w, char* out, size_t cap) {
  strlcpy(out, w.label, cap);
  const size_t n = strlen(out);
  if (n > 5 && !strcasecmp(out + n - 5, " week")) out[n - 5] = 0;
}

// the time to the reset, on the one window the PC's card says it of; else ""
void leftOf(const cqlink::Usage& u, int k, char* out, size_t cap) {
  out[0] = 0;
  const cqlink::UsageWindow* at = resetOf(u);
  if (at == &u.windows[k] && g.m.utcMs && at->reset > g.m.utcMs) spanText(at->reset - g.m.utcMs, true, out, cap);
}

// how old stale figures are, or under a minute that they are stale; else ""
void ageOf(const cqlink::Usage& u, char* out, size_t cap) {
  out[0] = 0;
  if (!u.old) return;
  char t[12];
  kit::ageText(t, sizeof(t), u.asof, g.m.utcMs);
  if (!strcmp(t, "now")) strlcpy(out, "stale", cap);  // "now" alone over grey figures says nothing
  else if (*t) snprintf(out, cap, "%s ago", t);
}

int pctOf(const cqlink::UsageWindow& w) { return constrain(static_cast<int>(w.pct), 0, 100); }

// where the bars begin and end, the same in every card
struct Cols {
  int bar, end;
};
Cols colsOf() {
  int label = 0, reset = 0;
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[i];
    for (int k = 0; k < u.windowCount; k++) {
      char name[sizeof(cqlink::UsageWindow::label)], left[12];
      labelOf(u.windows[k], name, sizeof(name));
      label = max(label, pen::width(&font_m, name));
      leftOf(u, k, left, sizeof(left));
      if (*left) reset = max(reset, kMarkWide + pen::width(&font_s, left));
    }
  }
  const int pct = pen::width(&font_m, "100%") + 1;
  return {kIn + min(label, kLabelMost) + kGap, kEnd - (reset ? reset + kGap : 0) - pct - kGap};
}

void usageCard(lv_layer_t* l, const cqlink::Usage& u, int y, const Cols& c) {
  card(l, y, highOf(u));
  char t[40], line[48];
  panel::fullName(u, t, sizeof(t));
  panel::bold(l, t, &font_l, kIn, y + 26, u.old ? hue.faint : hue.text);
  ageOf(u, t, sizeof(t));
  if (*t) pen::text(l, t, &font_s, kEnd, y + 26, hue.faint, Al::Right);
  const int pctEnd = c.end + kGap + pen::width(&font_m, "100%") + 1;
  for (int k = 0; k < u.windowCount; k++) {
    const cqlink::UsageWindow& w = u.windows[k];
    const float base = y + kNameHigh + k * kRowHigh + 16;
    char name[sizeof(w.label)];
    uint16_t at;
    labelOf(w, name, sizeof(name));
    if (pen::wrap(&font_m, name, kLabelMost, 1, line, sizeof(line), &at)) {
      pen::text(l, line + at, &font_m, kIn, base, u.old ? hue.faint : hue.dim);
    }
    const uint32_t tone = panel::barTone(u, w);
    const float wide = c.end - c.bar, full = wide * pctOf(w) / 100.0f;
    panel::rrFill(l, c.bar, base - 10, wide, 8, 4, hue.track.rgb, hue.track.o);
    if (full > 0) panel::rrFill(l, c.bar, base - 10, max(full, 8.0f), 8, 4, tone);
    snprintf(t, sizeof(t), "%d%%", pctOf(w));
    pen::text(l, t, &font_m, pctEnd, base, tone == hue.accent ? hue.text : tone, Al::Right);
    leftOf(u, k, t, sizeof(t));
    if (!*t) continue;
    const uint32_t ink = u.old ? hue.faint : w.limited ? hue.red : hue.dim;
    const float x = kEnd - pen::width(&font_s, t) - kMarkWide;
    panel::path(l, "M8.3,3.2 A3.8,3.8 0 1 0 8.8,5.4 M8.6,0.9 V3.4 H6.1", x, base - 11, 1.2f, 1.3f, ink);
    pen::text(l, t, &font_s, kEnd, base, ink, Al::Right);
  }
}

uint32_t usageLook() {
  uint32_t h = snap().usageCount + 1;
  char t[16];
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[usageOrder(i)];
    ageOf(u, t, sizeof(t));
    h = mixIn(mixIn(mixIn(h, kit::idOf(u.provider)), kit::idOf(t)), u.old + 2 * u.windowCount);
    for (int k = 0; k < u.windowCount; k++) {
      const cqlink::UsageWindow& w = u.windows[k];
      leftOf(u, k, t, sizeof(t));
      h = mixIn(mixIn(h, kit::idOf(w.label)), kit::idOf(t));
      h = mixIn(mixIn(h, pctOf(w) + 256 * w.limited), panel::barTone(u, w));
    }
  }
  return h;
}

// ---- the alerts: the PC's notice card (notice() in native/overlay/src/card.rs)

constexpr int kHeadHigh = 30, kTextHigh = 22, kNoteFoot = 8, kLines = 3;
constexpr int kTextX = kIn + 26;      // past the status glyph
constexpr float kFigK = 1.15f;        // a reload's seconds, of the clock's size on the PC
constexpr int kFigRoom = 48;          // and what its words leave them

struct Note {
  kit::Alert a;  // its kind and id; the index may be old by now
  int y, h;      // from the first card's top
  panel::Glyph shape;
  uint32_t sign;
  char head[sizeof(Shown::head)];
  char text[sizeof(Shown::text) + 16];
  uint16_t at[kLines];
  int lines, said;  // of them; from `said` on they are dim
  char fig[sizeof(Shown::fig)];  // a reload's seconds, else ""
};
Note* g_notes = nullptr;  // as they are drawn
int g_noteN = 0;
uint32_t g_noteLook = 0, g_shifted = 0;

// The limit ask's words, as Panel view's own box has them: the PC's sentence, its two
// halves on a line each, and the chats that can continue, dim, on what lines are left.
void askWords(Note& c, const char* plain, int room) {
  const cqlink::Ask& a = snap().ask;
  static char say[sizeof(a.say)], chats[sizeof(a.titles) + cqlink::kAskTitles * 4];
  strlcpy(say, *a.say ? a.say : plain, sizeof(say));
  if (char* dot = strstr(say, " \xC2\xB7 ")) {
    *dot = '\n';
    memmove(dot + 1, dot + 4, strlen(dot + 4) + 1);
  }
  chats[0] = 0;
  for (int i = 0; i < a.titleCount; i++) {
    if (i) strlcat(chats, " \xC2\xB7 ", sizeof(chats));
    strlcat(chats, a.titles[i], sizeof(chats));
  }
  c.said = c.lines = pen::wrap(&font_m, say, room, kLines, c.text, sizeof(c.text), c.at);
  if (!*chats || !c.said) return;
  const size_t used = c.at[c.said - 1] + strlen(c.text + c.at[c.said - 1]) + 1;
  uint16_t at[kLines];
  const int more = pen::wrap(&font_m, chats, room, kLines - c.said, c.text + used, sizeof(c.text) - used, at);
  for (int i = 0; i < more; i++) c.at[c.lines++] = used + at[i];
}

void layNotes(const kit::Alert* all, int n) {
  static Shown s;
  bool moved = n != g_noteN;
  int high = 0;
  for (int i = 0; i < n; i++) {
    Note& c = g_notes[i];
    describe(all[i], s);
    const bool runs = all[i].kind == kit::AlertKind::Reload && *s.fig;
    const int y = i ? high + kApart : 0;
    const uint32_t was = i < g_noteN ? c.a.id : 0;
    const int wasY = c.y, wasH = c.h;
    c.a = all[i];
    panel::signFor(all[i], c.shape, c.sign);
    strlcpy(c.head, s.head, sizeof(c.head));
    // describe()'s "PERMIT  #12" is spaced for Character view's face
    if (char* two = strstr(c.head, "  ")) memmove(two, two + 1, strlen(two));
    strlcpy(c.fig, runs ? s.fig : "", sizeof(c.fig));
    const int room = kEnd - kTextX - (runs ? kFigRoom : 0);
    if (all[i].kind == kit::AlertKind::Ask) askWords(c, s.text, room);
    else c.said = c.lines = pen::wrap(&font_m, s.text, room, kLines, c.text, sizeof(c.text), c.at);
    c.y = y;
    c.h = kHeadHigh + max(c.lines, 1) * kTextHigh + kNoteFoot;
    moved = moved || was != c.a.id || wasY != c.y || wasH != c.h;
    high = c.y + c.h;
  }
  g_noteN = n;
  g_high = high;
  if (moved) g_shifted = g.ms;
}

// a reload's seconds go on, in the cards as they stand
void countDown(const kit::Alert* all, int n) {
  static Shown s;
  for (int i = 0; i < g_noteN; i++) {
    Note& c = g_notes[i];
    if (!*c.fig) continue;
    for (int k = 0; k < n; k++) {
      if (all[k].kind != c.a.kind || all[k].id != c.a.id) continue;
      describe(all[k], s);
      if (!strcmp(c.fig, s.fig)) continue;
      strlcpy(c.fig, s.fig, sizeof(c.fig));
      glass::dirty(glass::Over, pen::area(kCardX, topNow() + c.y, kCardW, c.h));
    }
  }
}

void noteCard(lv_layer_t* l, const Note& c, int y) {
  card(l, y, c.h);
  panel::glyph(l, c.shape, kIn + 9, y + 19, 1.6f, c.sign);
  panel::bold(l, c.head, &font_s, kTextX, y + 24, c.sign);
  for (int i = 0; i < c.lines; i++) {
    pen::text(l, c.text + c.at[i], &font_m, kTextX, y + 46 + i * kTextHigh, i < c.said ? hue.text : hue.dim);
  }
  if (*c.fig) panel::digits(l, c.fig, 2, kEnd - panel::digitsWide(2) * kFigK, y + (c.h - 27 * kFigK) / 2, kFigK, hue.accent);
}

}  // namespace

// ---- the finger on either page (panel.h)

namespace panel {

void pageDown() {
  g_caught = g_by != g_byTo;
  g_byTo = g_by;
}

bool pageCaught() { return g_caught; }

void pageHold() {
  g_byHeld = g_byTo = g_by;
  g_speed = g_lastDy = 0;
  g_movedAt = g.ms;
}

void pageScroll(float dy) {
  if (const uint32_t ms = g.ms - g_movedAt; ms >= 15) {
    g_speed = pen::mix(g_speed, (g_lastDy - dy) * 1000 / ms, 0.5f);
    g_lastDy = dy;
    g_movedAt = g.ms;
  }
  scrollTo(g_byHeld - dy);
  g_byTo = g_by;
}

void pageThrow() {
  if (!g.anim || fabsf(g_speed) < 150) return;
  g_byTo = roundf(constrain(g_by + g_speed * 0.35f, 0.0f, byMost()));
}

// ---- all the usage (Page::Ring)

void usageOpen() { fromTop(); }

void usageCardsTick() {
  static uint32_t drawn = 0;
  coast();
  int high = 0;
  for (int i = 0; i < snap().usageCount; i++) high += highOf(snap().usage[usageOrder(i)]) + (i ? kApart : 0);
  g_high = high;
  fit();
  const uint32_t look = usageLook();
  if (look == drawn) return;
  drawn = look;
  glass::dirty(glass::Over, kColumn);
}

void drawUsageCards(lv_layer_t* l) {
  pen::fill(l, 0, 0, 466, 466, hue.frame);
  const Cols c = colsOf();
  int y = topNow();
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[usageOrder(i)];
    if (pen::touches(l, pen::area(kCardX, y, kCardW, highOf(u)))) usageCard(l, u, y, c);
    y += highOf(u) + kApart;
  }
}

// ---- the alerts (Page::Alerts)

bool alertPressed(float x, float y, kit::Alert& a) {
  if (x < kCardX || x >= kCardX + kCardW) return false;
  for (int i = 0; i < g_noteN; i++) {
    const float top = topNow() + g_notes[i].y;
    if (y < top || y >= top + g_notes[i].h) continue;
    a = g_notes[i].a;
    return true;
  }
  return false;
}

uint32_t alertsMovedAt() { return g_shifted; }

}  // namespace panel

// ---- shared (hud_in.h)

void alertsOpen() {
  if (!g_notes) g_notes = static_cast<Note*>(cqlink::psAlloc(sizeof(Note) * kit::kAlertMost));
  fromTop();
  g_noteN = g_high = 0;
  g_noteLook = 0;
}

void alertsTick() {
  if (!g_notes) return;
  coast();
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  // While a finger is on the glass the cards stand, so that what it pressed stays under it.
  if (g_noteLook && ui::touching()) return countDown(all, n);
  static Shown s;
  uint32_t h = n + 1;
  for (int i = 0; i < n; i++) {
    describe(all[i], s);
    h = mixIn(mixIn(mixIn(h, all[i].id), kit::idOf(s.head)), kit::idOf(s.text));
    h = mixIn(mixIn(h, s.rgb + s.mark), !*s.fig);
    if (all[i].kind != kit::AlertKind::Ask) continue;
    h = mixIn(h, kit::idOf(snap().ask.say));
    for (int k = 0; k < snap().ask.titleCount; k++) h = mixIn(h, kit::idOf(snap().ask.titles[k]));
  }
  if (h == g_noteLook) return countDown(all, n);
  g_noteLook = h;
  layNotes(all, n);
  fit();
  glass::dirty(glass::Over, kColumn);
}

void drawAlerts(lv_layer_t* l) {
  pen::fill(l, 0, 0, 466, 466, hue.frame);
  if (!g_noteN) return pen::text(l, "no alerts", &font_m, kC, kC + 6, hue.dim, Al::Mid);
  for (int i = 0; i < g_noteN; i++) {
    const int y = topNow() + g_notes[i].y;
    if (pen::touches(l, pen::area(kCardX, y, kCardW, g_notes[i].h))) noteCard(l, g_notes[i], y);
  }
}

}  // namespace hud
