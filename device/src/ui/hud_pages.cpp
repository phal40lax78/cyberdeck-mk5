// The smaller pages: a question with its two answers, and the wait for a reset.
#include <math.h>

#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;

// ---- the question

kit::AlertKind g_askKind = kit::AlertKind::Ask;
uint32_t g_askId = 0, g_askFrom = 0;
int g_askAt = 0;
int64_t g_askLong = 0;  // from when it was first seen to its deadline
char g_askText[600];
Box* g_askBox = nullptr;
int g_askLeft = -1;
bool g_askNew = false;  // the page has just been opened
uint32_t g_askLook = 0;

bool findAsk() {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  for (int i = 0; i < n; i++) {
    if (all[i].kind != g_askKind || all[i].id != g_askId) continue;
    g_askAt = all[i].index;
    return true;
  }
  return false;
}

const char* yesName() {
  static char go[24];
  if (g_askKind != kit::AlertKind::Ask) return strcmp(snap().reloads[g_askAt].state, "anyway") ? "Reload" : "Reload anyway";
  snprintf(go, sizeof(go), "Continue %ld", static_cast<long>(snap().ask.count));
  return go;
}
const char* noName() { return g_askKind == kit::AlertKind::Ask ? "Leave them" : "Later"; }

// ---- the wait

int g_waitFor = 0;
uint32_t g_waitLook = 0;

const cqlink::UsageWindow* waitWindow() {
  return g_waitFor < snap().usageCount ? resetOf(snap().usage[g_waitFor]) : nullptr;
}

void medal(lv_layer_t* l, float deg, bool sun) {
  const pen::Pt c = pen::at(202, deg);
  pen::disc(l, c.x, c.y, 20, 0x8A2A38);
  pen::disc(l, c.x, c.y, 18.5f, 0x16080F);
  if (sun) {
    pen::disc(l, c.x, c.y, 6, 0xFFC46B);
    for (int i = 0; i < 8; i++) {
      const float a = i * static_cast<float>(M_PI) / 4, x = cosf(a), y = sinf(a);
      pen::line(l, {c.x + 9 * x, c.y + 9 * y}, {c.x + 13 * x, c.y + 13 * y}, 2, 0xFFC46B);
    }
  } else {
    pen::disc(l, c.x, c.y, 10, 0x58D9DC);
    pen::disc(l, c.x + 5, c.y - 3, 8.5f, 0x16080F);
  }
}

void knob(lv_layer_t* l, float deg, uint32_t rgb) {
  const pen::Pt c = pen::at(202, deg);
  pen::disc(l, c.x, c.y, 21, 0x12060F);
  pen::disc(l, c.x, c.y, 13, rgb);
}

}  // namespace

// ---- the question

void askOpen(kit::AlertKind kind, uint32_t id) {
  g_askKind = kind;
  g_askId = id;
  g_askFrom = g.ms;
  g_askLong = 0;
  g_askLook = 0;
  g_askLeft = -1;
  g_askNew = true;
}

uint32_t askNow() { return g_askId; }
kit::AlertKind askNowKind() { return g_askKind; }
bool askTick() {
  if (!g.m.linked || !findAsk()) return false;
  if (!g_askBox && !(g_askBox = boxNew())) return false;
  const bool cont = g_askKind == kit::AlertKind::Ask;
  char t[cqlink::textSize(max(cqlink::kReloadChars, cqlink::kAskSayChars))];
  const char* tag = "";
  if (cont) {
    const cqlink::Ask& a = snap().ask;
    if (*a.say) strlcpy(t, a.say, sizeof(t));
    else snprintf(t, sizeof(t), "%ld can continue", static_cast<long>(a.count));  // an overlay before `say`
    if (a.count == 1 && a.titleCount) tag = a.titles[0];
    const int64_t left = a.deadline - g.m.utcMs;
    if (g.m.utcMs && left > 0 && left > g_askLong) g_askLong = left;
    const int px = g_askLong > 0 ? static_cast<int>(max<int64_t>(left, 0) * 312 / g_askLong) : -1;
    if (px != g_askLeft) {
      if ((px < 0) != (g_askLeft < 0)) g_askLook = 0;
      g_askLeft = px;
      g_askBox->left = px / 312.0f;
      glass::dirty(glass::Over, boxArea(*g_askBox));
    }
  } else {
    strlcpy(t, snap().reloads[g_askAt].text, sizeof(t));
  }
  const uint32_t h = kit::idOf(t) + kit::idOf(yesName());
  if (h != g_askLook) {
    g_askLook = h;
    const BoxRow rows[2] = {{yesName(), true, true}, {noName(), false, false}};
    boxLay(*g_askBox, {talkVoice(), t, tag, rows, 2, 0, g_askLeft >= 0, kBoxL, kBoxR, kBoxFoot}, g_askNew);
    g_askNew = false;
    glass::dirty(glass::Over);
  }
  if (boxMoves(*g_askBox)) glass::dirty(glass::Over, boxArea(*g_askBox));
  return true;
}

bool askTap(float x, float y) {
  if (!g.m.linked || !findAsk() || !g_askBox) return true;  // gone, or at another place in the list by now
  const int row = boxRowAt(*g_askBox, x, y);
  if (row < 0) {
    if (boxHas(*g_askBox, y)) boxHurry(*g_askBox);
    return false;
  }
  const bool yes = !row;
  if (g_askKind == kit::AlertKind::Ask) cqlink::tcp::act(yes ? "ask-go" : "ask-leave", "", "");
  else cqlink::tcp::act("reload", snap().reloads[g_askAt].key, yes ? "reload" : "later");
  return true;
}

void drawAsk(lv_layer_t* l) {
  if (findAsk() && g_askBox) boxDraw(l, *g_askBox);
}

// ---- the wait

// noon on top, a day round
float dayDeg(int64_t utc) {
  const int64_t min = (utc / 60000 + g.m.tz) % 1440;
  return fmodf(min / 4.0f + 180, 360);
}

void leftText(char* out, size_t cap, int64_t ms) {
  const long min = static_cast<long>((ms + 59999) / 60000);
  if (min >= 1440) snprintf(out, cap, "%ld d %ld h", min / 1440, min / 60 % 24);
  else if (min >= 60) snprintf(out, cap, "%ld h %ld m", min / 60, min % 60);
  else snprintf(out, cap, "%ld m", min);
}

bool waitHas(int provider) {
  g_waitFor = provider;
  return waitWindow() != nullptr;
}

void waitOpen(int provider) {
  g_waitFor = provider;
  g_waitLook = 0;
}

bool waitTick() {
  const cqlink::UsageWindow* w = waitWindow();
  if (!g.m.linked || !w) return false;
  const uint32_t h = static_cast<uint32_t>(g.m.utcMs / 60000) ^ static_cast<uint32_t>(w->reset / 1000);
  if (h != g_waitLook) {
    g_waitLook = h;
    glass::dirty(glass::Over);
  }
  return true;
}

void drawWait(lv_layer_t* l) {
  const cqlink::UsageWindow* w = waitWindow();
  if (!w) return;
  char name[24], t[64], to[24];
  const int64_t left = w->reset - g.m.utcMs;
  const bool known = g.m.utcMs && left > 0;
  pen::arc(l, 220, 36, 0, 360, 0x7A1626, 158);
  for (int d = 0; d < 360; d += 15) {
    pen::arc(l, 230, 2, d + 1.1f, d + 13.9f, 0xE8404F);
    pen::arc(l, 185, 2, d + 2, d + 13, 0xE8404F);
  }
  if (known) {
    const float f = dayDeg(g.m.utcMs), e = f + min(360.0f, left / 240000.0f);
    pen::arc(l, 220, 36, f, e, 0x5EC8D6, 199);
    pen::arc(l, 230, 6, f, e, 0xA8FBFF);
    knob(l, f, 0xFF4F58);
    knob(l, e, 0x58D9DC);
    char span[12];
    leftText(to, sizeof(to), left);
    snprintf(t, sizeof(t), "%s %s", w->limited ? "Wait" : "Resets in", to);
    pen::text(l, t, &font_title, kC, 328, w->limited ? pen::kRed : pen::kCyan, Al::Mid);
    kit::clockText(span, sizeof(span), g.m.utcMs, g.m.tz);
    kit::whenText(to, sizeof(to), w->reset, g.m.utcMs, g.m.tz);
    pen::text(l, span, &font_big, kC - 14, 362, pen::kRed, Al::Right);
    pen::text(l, to, &font_big, kC + 14, 362, pen::kCyan);
    const pen::Pt a[3] = {{kC - 5, 346}, {kC + 6, 353}, {kC - 5, 360}};
    pen::poly(l, a, 3, pen::kRed);
  } else {
    pen::text(l, w->limited ? "Wait" : "Resets", &font_title, kC, 328, pen::kRed, Al::Mid);
  }
  providerName(snap().usage[g_waitFor], name, sizeof(name));
  snprintf(t, sizeof(t), "%s %s%s", name, w->label, w->limited ? " LIMIT" : "");
  pen::text(l, t, &font_s, kC, 388, 0xC9A7AC, Al::Mid);
  medal(l, 0, true);
  medal(l, 180, false);
}

}  // namespace hud
