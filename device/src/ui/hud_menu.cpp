// The usage as the game's attribute screen has its six attributes, and the alerts as
// its buffs, in a row that slides. Those pages are Character view's: of this file Panel
// view has only what an alert says (describe()), its own pages in panel/pages.cpp.
#include "alert.h"

namespace hud {

#if !CHATQ_PANEL
namespace {

using pen::Al;

uint32_t mixIn(uint32_t h, uint32_t v) { return (h ^ v) * 16777619u; }

// ---- the usage: sizes and hues from the game's screen, lighter than there: on the
// glass its own dark reds and greys were hard to see

constexpr uint32_t kHexFill = 0x4A1C29, kHexEdge = 0xD2506A, kCoreFill = 0x232240, kCoreEdge = 0x93B0BC, kTrace = 0x7E2F42,
                   kInk = 0x8CF7E8, kInkDim = 0x6CC9BE;
constexpr float kBig = 1.13f;  // the ring's size, as large as the glass takes
constexpr int kHexes = 6;
static_assert(kHexes >= cqlink::kProviders);
// about the middle, the provider nearest its limit first; the glass bends them outwards
constexpr pen::Pt kHexAt[kHexes] = {{-105, -86}, {0, -141}, {105, -86}, {-105, 86}, {105, 86}, {0, 141}};

// One of the six, notched outside and with a tab in its notch inside. `wideOut`: its
// outer side is the wide one.
void hex(lv_layer_t* l, float x, float y, bool top, bool wideOut) {
  if (!pen::touches(l, pen::area(x - 78, y - 56, 156, 112))) return;
  const float w = 67, h = 44, wide = 38, thin = 25, deep = 9, low = 7, o = top ? -1 : 1;  // o: which way is out
  const float a = wideOut ? wide : thin, b = wideOut ? thin : wide;
  auto at = [&](float dx, float dy) { return pen::Pt{x + dx * kBig, y + dy * o * kBig}; };  // dy grows outwards
  const float n = min(a - 5, 29.0f), m = min(b - 3, 28.0f);                   // half of each notch
  // filled in parts, as the notches show what is behind
  const float an = a + (w - a) * deep / (h - 5), bn = b + (w - b) * low / (h - 5);
  const pen::Pt body[8] = {at(-an, h - deep), at(an, h - deep), at(w, 5), at(w, -5),
                           at(bn, low - h),   at(-bn, low - h), at(-w, -5), at(-w, 5)};
  pen::poly(l, body, 8, kHexFill);
  for (const float s : {-1.0f, 1.0f}) {
    const pen::Pt out[4] = {at(s * n, h), at(s * a, h), at(s * an, h - deep - 1), at(s * (n - 5), h - deep - 1)};  // 1 over the body: no seam
    const pen::Pt in[4] = {at(s * m, -h), at(s * b, -h), at(s * bn, low - h + 1), at(s * (m - 4), low - h + 1)};
    pen::poly(l, out, 4, kHexFill);
    pen::poly(l, in, 4, kHexFill);
  }
  const pen::Pt tab[6] = {at(-m + 4, -h - 3), at(m - 4, -h - 3),     at(m - 4, -h + 2),
                          at(m - 7, -h + 4.5f), at(-m + 7, -h + 4.5f), at(-m + 4, -h + 2)};
  pen::poly(l, tab, 6, kHexFill);
  pen::loop(l, tab, 6, 1.2f, kHexEdge);
  const pen::Pt e[16] = {at(-a, h), at(-n, h), at(-n + 5, h - deep), at(n - 5, h - deep), at(n, h),        at(a, h),
                         at(w, 5),  at(w, -5), at(b, -h),            at(m, -h),           at(m - 4, low - h), at(-m + 4, low - h),
                         at(-m, -h), at(-b, -h), at(-w, -5),         at(-w, 5)};
  for (int i = 0; i < 16; i++) pen::line(l, e[i], e[(i + 1) % 16], 1.3f, kHexEdge);
}

// What stands in the middle of the six: a diamond in two halves, and the traces to them.
// Its points are those of the game's picture, about (680, 550) there.
void core(lv_layer_t* l) {
  constexpr float k = 0.125f * kBig;
  auto at = [&](float px, float py) { return pen::Pt{kC + (px - 680) * k, kC + (py - 550) * k}; };
  for (const bool right : {false, true}) {
    auto of = [&](float px, float py) { return at(right ? 1360 - px : px, py); };
    for (const bool down : {false, true}) {
      auto tr = [&](float px, float py) { return of(px, down ? 1100 - py : py); };
      for (int i = 0; i < 5; i++) {
        const float o = i * 15;
        const pen::Pt a[4] = {tr(90 + o, 90), tr(240 + o * 0.4f, 260 - o), tr(355 - o * 0.4f, 260 - o), tr(435 - o, 180 - o)};
        const pen::Pt b[4] = {tr(50 + o, 110), tr(230 - o, 290 - o * 0.4f), tr(230 - o, 385 - o * 0.4f), tr(160 - o, 470 - o)};
        for (int j = 0; j < 3; j++) {
          pen::line(l, a[j], a[j + 1], 1, kTrace);
          pen::line(l, b[j], b[j + 1], 1, kTrace);
        }
      }
    }
    for (int i = 0; i < 4; i++) {
      pen::line(l, of(672 - i * 22, -20), of(672 - i * 22, 205), 1, kTrace);
      pen::line(l, of(672 - i * 22, 1060), of(672 - i * 22, 1120), 1, kTrace);
    }
    const pen::Pt outer[4] = {of(137, 530), of(488, 179), of(488, 921), of(137, 570)};
    const pen::Pt inner[4] = {of(480, 270), of(655, 445), of(655, 640), of(480, 812)};
    pen::poly(l, outer, 4, kCoreFill);
    pen::poly(l, inner, 4, kCoreFill);
    const pen::Pt e[12] = {of(585, 80),  of(615, 80),  of(480, 215),   of(480, 270),   of(655, 445), of(655, 640),
                           of(480, 812), of(480, 885), of(615, 1020), of(585, 1020), of(137, 570), of(137, 530)};
    for (int i = 0; i < 12; i++) pen::line(l, e[i], e[(i + 1) % 12], 1.4f, kCoreEdge);
  }
  const pen::Pt up[6] = {at(550, 225), at(808, 225), at(838, 285), at(700, 422), at(655, 422), at(520, 285)};
  const pen::Pt low[6] = {at(550, 845), at(808, 845), at(838, 905), at(700, 1040), at(660, 1040), at(520, 905)};
  const pen::Pt s1[4] = {at(107, 540), at(290, 725), at(232, 808), at(45, 618)};
  const pen::Pt s2[4] = {at(290, 730), at(430, 870), at(398, 908), at(268, 780)};
  const pen::Pt s3[5] = {at(430, 870), at(630, 1062), at(575, 1115), at(540, 1115), at(390, 960)};
  pen::poly(l, up, 6, kCoreFill);
  pen::poly(l, low, 6, kCoreFill);
  pen::poly(l, s1, 4, kCoreFill);
  pen::poly(l, s2, 4, kCoreFill);
  pen::poly(l, s3, 5, kCoreFill);
}

// What the i-th hex says, in per cent left: the 5 hours' with the week's under it; with
// no 5 hours the week's; of quotas (Copilot's) the one nearest its end, by its name.
struct Says {
  char name[24], big[8], under[24];
  bool old;
};
void saysOf(int i, Says& s) {
  const cqlink::Usage& u = snap().usage[usageOrder(i)];
  const cqlink::UsageWindow *five = nullptr, *week = nullptr, *quota = nullptr;
  for (int k = 0; k < u.windowCount; k++) {
    const cqlink::UsageWindow& w = u.windows[k];
    const size_t n = strlen(w.label);
    if (!strcasecmp(w.label, "5h")) five = &w;
    else if (!strcasecmp(w.label, "week")) week = &w;
    else if (n > 5 && !strcasecmp(w.label + n - 5, " week")) continue;  // a model's own
    else if (!quota || w.pct > quota->pct) quota = &w;
  }
  auto left = [](const cqlink::UsageWindow& w) { return 100 - constrain(static_cast<int>(w.pct), 0, 100); };
  providerName(u, s.name, sizeof(s.name));
  s.big[0] = s.under[0] = 0;
  s.old = u.old;
  const cqlink::UsageWindow* const main = five ? five : week ? week : quota;
  if (!main) return;
  snprintf(s.big, sizeof(s.big), "%d%%", left(*main));
  if (five && week) snprintf(s.under, sizeof(s.under), "WEEK %d%%", left(*week));
  else if (!five) strlcpy(s.under, main->label, sizeof(s.under));
  for (char* p = s.under; *p; p++) *p = toupper(*p);
}

// the soonest reset of them all, "" when none is known
void resetText(char* out, size_t cap) {
  int64_t next = 0;
  for (int i = 0; i < snap().usageCount; i++) {
    const int64_t to = snap().usage[i].expReset;
    if (to > g.m.utcMs && (!next || to < next)) next = to;
  }
  out[0] = 0;
  if (next && g.m.utcMs) spanText(next - g.m.utcMs, true, out, cap);
}

// ---- the alerts

constexpr uint32_t kBuff = 0x143F44, kBuffOut = 0x0D100E, kBuffEdge = 0x3A6656, kBuffTime = 0x9FF3F0, kWords = 0x9FC4C4;
constexpr float kStep = 118, kHalf = 44, kRowY = 178, kHeadY = 270, kWordsY = 304, kLineHigh = 27;
constexpr int kWordsWide = 330, kLines = 3;
const lv_area_t kIconsArea = {0, 94, 465, 230}, kWordsArea = {0, 240, 465, 374};
constexpr int kRunMs = 250;  // a reload's 30 s go once round its box, about 350 pixels

float g_at = 0;       // which alert stands in the middle, on its way there too
int g_to = 0;         // the one it goes to
uint32_t g_id = 0;    // and that one's id: it stays in the middle when others come and go
float g_hold = 0;     // g_at when a finger took it
uint32_t g_ids[kit::kAlertMost] = {};  // the row as it was last looked at
int g_count = 0;
// One is gone: from `g_gapAt` on, or before it, the others are yet to close up, 1 to 0.
float g_gap = 0;
int g_gapAt = 0;
bool g_gapLeft = false;
uint32_t g_look = 0, g_place = 0;
int g_said = -1;  // whose words are drawn

float alertX(int i) {
  const float off = g_gapLeft ? (i < g_gapAt ? -g_gap : 0) : (i >= g_gapAt ? g_gap : 0);
  return kC + (i - g_at + off) * kStep;
}
int middle() { return constrain(static_cast<int>(lroundf(g_at)), 0, max(0, g_count - 1)); }

// the row as it is by now
int rowNow(kit::Alert all[kit::kAlertMost]) {
  const int n = kit::alerts(snap(), cards(), all);
  bool same = n == g_count;
  for (int i = 0; same && i < n; i++) same = all[i].id == g_ids[i];
  if (same) return n;
  int now = -1;
  for (int i = 0; i < n; i++) {
    if (all[i].id == g_id) now = i;
  }
  if (g.anim && n == g_count - 1) {
    int k = 0;
    while (k < n && all[k].id == g_ids[k]) k++;
    g_gap = 1;
    g_gapAt = k;
    g_gapLeft = now >= 0 && k <= now;
  } else {
    g_gap = 0;
  }
  if (now >= 0) {
    g_at += now - g_to;
    g_hold += now - g_to;
    g_to = now;
  } else {
    g_to = constrain(g_to, 0, max(0, n - 1));
  }
  g_count = n;
  for (int i = 0; i < n; i++) g_ids[i] = all[i].id;
  g_id = n ? all[g_to].id : 0;
  return n;
}

bool timed(const kit::Alert& a) { return a.kind == kit::AlertKind::Reload && snap().reloads[a.index].seen; }

// One of the game's buffs: `lit` of it left, up to the top clockwise, the rest gone dark.
void buff(lv_layer_t* l, const Shown& s, float x, float lit, const char* time, long stack) {
  constexpr float z = kHalf, k = z * 0.33f;
  static const pen::Pt box[6] = {{-z, -z}, {z - k, -z}, {z, -z + k}, {z, z}, {-z + k, z}, {-z, z - k}};
  auto on = [&](float dx, float dy) { return pen::Pt{x + dx, kRowY + dy}; };
  pen::Pt p[6], e[8];
  for (int i = 0; i < 6; i++) p[i] = on(box[i].x, box[i].y);
  pen::poly(l, p, 6, kBuff);
  icon(l, s.icon, [&](float dx, float dy) { return on(dx * z / 22, dy * z / 22); }, 4.5f, pen::kCyan);
  if (lit < 1) {
    const int n = edgeOf(box, 0, 1 - lit, e);
    for (int i = 1; i < n; i++) {
      const pen::Pt part[3] = {on(0, 0), on(e[i - 1].x, e[i - 1].y), on(e[i].x, e[i].y)};
      pen::poly(l, part, 3, kBuffOut, 175);
    }
    pen::loop(l, p, 6, 1.6f, kBuffEdge);
  }
  if (lit >= 1) {
    pen::loop(l, p, 6, 4, pen::kCyan);
  } else if (lit > 0) {
    const int n = edgeOf(box, 1 - lit, 1, e);
    for (int i = 1; i < n; i++) pen::line(l, on(e[i - 1].x, e[i - 1].y), on(e[i].x, e[i].y), 4, pen::kCyan);
  }
  if (*time) pen::text(l, time, &font_big, x, kRowY - z - 10, kBuffTime, Al::Mid);
  if (stack > 1) {
    char t[12];
    snprintf(t, sizeof(t), "x%ld", stack);
    pen::text(l, t, &font_s, x + z - 5, kRowY + z - 6, pen::kCyan, Al::Right);
  }
}

}  // namespace
#endif

// ---- alert.h

void describe(const kit::Alert& a, Shown& s) {
  const cqlink::Snapshot& n = snap();
  s.icon = '!';
  s.rgb = a.rgb;
  s.mark = 0;
  s.lit = 1;
  s.head[0] = s.text[0] = s.fig[0] = 0;
  switch (a.kind) {
    case kit::AlertKind::Permit: {
      const cqlink::PermitCard& c = cards().permit[a.index];
      s.icon = 'p';
      s.rgb = pen::kYellow;
      // no number: the call is one of a chat the user runs
      if (c.n > 0) snprintf(s.head, sizeof(s.head), "PERMIT  #%ld", static_cast<long>(c.n));
      else snprintf(s.head, sizeof(s.head), "PERMIT");
      snprintf(s.text, sizeof(s.text), "%s: %s", c.tool, c.chat);
      break;
    }
    case kit::AlertKind::Question: {
      const cqlink::AskCard& c = cards().ask[a.index];
      s.icon = '?';
      s.rgb = pen::kYellow;
      strlcpy(s.head, "QUESTION", sizeof(s.head));
      strlcpy(s.text, *c.chat ? c.chat : c.q[0].text, sizeof(s.text));
      break;
    }
    case kit::AlertKind::Ask: {
      s.icon = 'r';
      s.rgb = pen::kRed;
      strlcpy(s.head, "CONTINUE?", sizeof(s.head));
      snprintf(s.text, sizeof(s.text), "%ld can continue", static_cast<long>(n.ask.count));
      break;
    }
    case kit::AlertKind::Reload: {
      const cqlink::Reload& r = n.reloads[a.index];
      s.icon = 'r';
      s.rgb = pen::kCyan;
      strlcpy(s.head, "RELOAD", sizeof(s.head));
      strlcpy(s.text, *r.window ? r.window : "a VS Code window", sizeof(s.text));
      if (r.seen && g.m.utcMs) {
        const int left = constrain(static_cast<int>(cqlink::kReloadMs - (g.m.utcMs - r.seen)), 0, static_cast<int>(cqlink::kReloadMs));
        s.lit = static_cast<float>(left) / cqlink::kReloadMs;
        snprintf(s.fig, sizeof(s.fig), "%d", (left + 999) / 1000);
      }
      break;
    }
    case kit::AlertKind::Note: {
      const cqlink::Note& t = n.notes[a.index];
      s.rgb = t.red ? pen::kRed : pen::kCyan;
      s.mark = strcmp(t.tone, "error") ? 0 : pen::kRed;
      s.lit = t.lit / 100.0f;
      strlcpy(s.fig, t.fig, sizeof(s.fig));
      strlcpy(s.head, t.word, sizeof(s.head));
      if (!strcmp(s.head, "MEMORY") || !strcmp(s.head, "LEAK")) s.icon = 'm';
      if (!strcmp(s.head, "STATUS")) s.icon = 's';
      strlcpy(s.text, t.text, sizeof(s.text));
      break;
    }
  }
  if (!s.mark) s.mark = s.lit > 0 ? s.rgb : kBoxTrack;
}

#if !CHATQ_PANEL
// Where a ray from the middle at turn `u` leaves the box.
static pen::Pt rayHit(const pen::Pt p[6], float u) {
  const float a = 2 * static_cast<float>(M_PI) * u, dx = sinf(a), dy = -cosf(a);
  float best = 99;
  for (int i = 0; i < 6; i++) {
    const pen::Pt &a0 = p[i], &b0 = p[(i + 1) % 6];
    const float ex = b0.x - a0.x, ey = b0.y - a0.y, den = dx * ey - dy * ex;
    if (fabsf(den) < 1e-6f) continue;
    const float t = (a0.x * ey - a0.y * ex) / den, s = (a0.x * dy - a0.y * dx) / den;
    if (t > 0 && s >= -1e-4f && s <= 1.0001f) best = min(best, t);
  }
  return {dx * best, dy * best};
}

int edgeOf(const pen::Pt box[6], float u0, float u1, pen::Pt out[8]) {
  int n = 0;
  out[n++] = rayHit(box, u0);
  for (int i = 1; i <= 6; i++) {  // the corners from the top right on, the top left last
    const pen::Pt& c = box[i % 6];
    const float u = fmodf(atan2f(c.x, -c.y) / (2 * static_cast<float>(M_PI)) + 1, 1);
    if (u > u0 && u < u1) out[n++] = c;
  }
  out[n++] = rayHit(box, u1);
  return n;
}

// ---- the usage's page

void drawHexes(lv_layer_t* l) {
  core(l);
  static Says s;
  for (int i = 0; i < kHexes; i++) {
    const float x = kC + kHexAt[i].x * kBig, y = kC + kHexAt[i].y * kBig;
    hex(l, x, y, i < 3, i != 1 && i != 5);
    if (i >= snap().usageCount) continue;
    saysOf(i, s);
    const float at = i < 3 ? y : y - 3;  // off the narrow side
    pen::text(l, s.name, &font_m, x, at - 14, s.old ? kInkDim : kInk, Al::Mid);
    pen::text(l, s.big, &font_big, x, at + 12, s.old ? kInkDim : kInk, Al::Mid);
    pen::text(l, s.under, &font_s, x, at + 32, s.old ? kInkDim : kInk, Al::Mid);
  }
  char t[16];
  resetText(t, sizeof(t));
  if (!*t) return;
  pen::text(l, t, &font_big, kC, kC + 30, kInk, Al::Mid);
  pen::text(l, "RESET", &font_s, kC, kC + 48, kInk, Al::Mid);
}

void hexesTick() {
  static uint32_t drawn = 0;
  static Says s;
  uint32_t h = snap().usageCount + 1;
  for (int i = 0; i < snap().usageCount; i++) {
    saysOf(i, s);
    h = mixIn(mixIn(mixIn(mixIn(h, kit::idOf(s.name)), kit::idOf(s.big)), kit::idOf(s.under)), s.old);
  }
  char t[16];
  resetText(t, sizeof(t));
  h = mixIn(h, kit::idOf(t));
  if (h == drawn) return;
  drawn = h;
  glass::dirty(glass::Over);
}

// ---- the alerts' page

void alertsOpen() {
  g_at = g_gap = g_hold = 0;
  g_to = 0;
  g_id = 0;
  g_count = 0;
  kit::Alert all[kit::kAlertMost];
  rowNow(all);
}

void alertsHold() { g_hold = g_at; }

// past an end it gives a little
void alertsPull(float dx) {
  const float to = g_hold - dx / kStep, in = constrain(to, 0.0f, static_cast<float>(max(0, g_count - 1)));
  g_at = in + constrain((to - in) * 0.3f, -0.14f, 0.14f);
}

// a short quick one goes one on, a long one as far as it went
void alertsLet(float dx) {
  const int near = middle();
  if (fabsf(dx) < 8) g_to = near;
  else g_to = constrain(dx < 0 ? max(g_to + 1, near) : min(g_to - 1, near), 0, max(0, g_count - 1));
  g_id = g_count ? g_ids[g_to] : 0;
}

void alertsEase(float eased, bool held) {
  g_gap = g.anim && g_gap > 0.01f ? g_gap * (1 - eased) : 0;
  if (held || g_at == g_to) return;
  g_at += (g_to - g_at) * eased;
  if (!g.anim || fabsf(g_to - g_at) < 0.005f) g_at = g_to;
}

int alertAt(float x, float y) {
  if (y >= kWordsArea.y1 && y < kWordsArea.y2) return g_count && fabsf(x - kC) < kWordsWide / 2 ? middle() : -1;
  if (y < kIconsArea.y1 || y >= kWordsArea.y1) return -1;
  for (int i = 0; i < g_count; i++) {
    if (fabsf(x - alertX(i)) < kStep / 2) return i;
  }
  return -1;
}

bool alertsGo(int i) {
  if (i == g_to) return true;
  g_to = constrain(i, 0, max(0, g_count - 1));
  g_id = g_count ? g_ids[g_to] : 0;
  return false;
}

void alertsTick() {
  kit::Alert all[kit::kAlertMost];
  const int n = rowNow(all);
  static Shown s;
  uint32_t h = n + 1;
  for (int i = 0; i < n; i++) {
    describe(all[i], s);
    h = mixIn(mixIn(mixIn(h, all[i].id), kit::idOf(s.head)), kit::idOf(s.text));
  }
  if (h != g_look) {
    g_look = h;
    glass::dirty(glass::Over);
  }
  const uint32_t place = mixIn(lroundf(g_at * kStep * 2), lroundf(g_gap * kStep * 2));
  if (place != g_place) {
    g_place = place;
    glass::dirty(glass::Over, kIconsArea);
    glass::still();
  }
  if (const int now = middle(); now != g_said) {
    g_said = now;
    glass::dirty(glass::Over, kWordsArea);
  }
  static uint32_t ran = 0;
  if (const uint32_t t = static_cast<uint32_t>(g.m.utcMs / kRunMs); t != ran) {
    ran = t;
    for (int i = 0; i < n; i++) {
      if (timed(all[i])) glass::dirty(glass::Over, pen::area(alertX(i) - 50, kIconsArea.y1, 100, kIconsArea.y2 - kIconsArea.y1));
    }
  }
}

void drawAlerts(lv_layer_t* l) {
  kit::Alert all[kit::kAlertMost];
  const int n = rowNow(all);
  if (!n) return pen::text(l, "NO ALERTS", &font_m, kC, kC + 6, kInkDim, Al::Mid);
  static Shown s;
  for (int i = 0; i < n; i++) {
    const float x = alertX(i);
    if (!pen::touches(l, pen::area(x - 50, kIconsArea.y1, 100, kIconsArea.y2 - kIconsArea.y1))) continue;
    describe(all[i], s);
    const bool runs = timed(all[i]);
    buff(l, s, x, runs ? s.lit : 1, runs ? s.fig : "", all[i].kind == kit::AlertKind::Ask ? snap().ask.count : 0);
  }
  if (!pen::touches(l, kWordsArea)) return;
  describe(all[middle()], s);
  static char line[sizeof(s.text) + 16];
  uint16_t at[kLines];
  pen::text(l, s.head, &font_big, kC, kHeadY, pen::kCyan, Al::Mid);
  const int lines = pen::wrap(&font_l, s.text, kWordsWide, kLines, line, sizeof(line), at);
  for (int i = 0; i < lines; i++) pen::text(l, line + at[i], &font_l, kC, kWordsY + i * kLineHigh, kWords, Al::Mid);
}

#endif

#if CHATQ_DEV
void alertsDemo(cqlink::Snapshot& s, cqlink::Cards& c) {
  if (c.permitCount) c.permitCount--;
  else if (c.askCount) c.askCount--;
  else if (s.hasAsk) s.hasAsk = false;
  else if (s.reloadCount) s.reloadCount--;
  else if (s.noteCount) s.noteCount--;
}
#endif

}  // namespace hud
