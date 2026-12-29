// The bar while a skin arrives: the data transfer's, frame for frame at 59 a
// second. Places are the capture's screen pixels; X() and Y() bring them onto
// the glass, all by the same scale. The red one of the same make stands while the
// WiFi is joined and the PC looked for; when neither comes, the flatline's
// CONNECTION LOST box says why.
#include <math.h>

#include "../sys/nvs.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;
using pen::Pt;

constexpr float kScale = 0.62f;
constexpr float X(float x) { return 56 + (x - 690) * kScale; }
constexpr float Y(float y) { return 288.5f + (y - 696) * kScale; }
constexpr float kLeft = 759, kRight = 1259, kTop = 696.5f, kLid = 701.5f, kFoot = 740;
const lv_area_t kArea = {40, 268, 440, 346};

constexpr uint32_t kFill = 0x39FDFC, kInk = 0x6FF5E8, kLine = 0x7ACABF, kGlass = 0x3F9A96;
constexpr uint32_t kDoneFill = 0xFF5159, kDoneInk = 0xF25560, kDoneLine = 0xE64655;
constexpr uint32_t kPanel = 0x0A0812, kShade = 0x06040A;

constexpr int kBuilt = 60, kGone = 96;  // frames: the bar has come; it has left

int g_last = -1;            // the per cent last seen, -1 with nothing arriving
uint32_t g_landed = 0;
uint32_t g_from = 0, g_doneAt = 0;
bool g_on = false, g_done = false;
int g_step = -1;
bool g_link = false;   // the red one: it is the PC that is waited for, no skin
bool g_under = false;  // the red one, a line spoken where it stands: it waits, unseen

// how long each is waited for before it counts as lost
constexpr uint32_t kJoinMs = 45000, kSyncMs = 20000;
const char* g_title = "";  // the red one's
const char* g_lost = "";

int frameOf(uint32_t since) { return static_cast<int>(min<uint32_t>((g.ms - since) * 59 / 1000, 10000)); }

uint8_t op(float a) { return lroundf(255 * constrain(a, 0.0f, 1.0f)); }

// ---- the frames

struct Frame {
  bool red = false;
  float icon = 0, ghost = 0, dx = 0;  // the ghost is the box that leaves the icon, by its size
  float words = 0, small = 0;         // the title; the per cent and the connection
  float track[2][2] = {};             // the two thin lines and the foot, from and to, as shares
  float foot[2] = {};
  float lines = 1;
  float fill = 0;
  float panel = 0;                    // how far down the dark ground reaches
  float sides = 0;
  float mark = 0;                     // the protocol block
};

void whole(float (&s)[2]) { s[0] = 0, s[1] = 1; }

Frame coming(int k, float share) {
  Frame f;
  if (k < 7) return f;
  f.icon = k <= 12 ? 1 : k <= 18 ? .35f : 1;
  if (k >= 19 && k <= 34) f.ghost = 1.2f + (k - 19) * .035f;
  static constexpr float kSlide[4] = {100, 68, 36, 4};
  f.dx = k < 35 ? 126 : k < 43 ? kSlide[(k - 35) / 2] : 0;
  f.words = f.small = k < 38 ? 0 : k <= 45 ? .1f + (k - 38) * .08f : k < 54 ? .7f : 1;
  if (k >= 41) {
    f.lines = k < 43 ? .5f : 1;
    whole(f.track[0]), whole(f.track[1]);
    if (k < 43) f.track[0][0] = .54f, f.track[0][1] = .8f, f.track[1][1] = 0;
    else if (k < 46) f.track[0][0] = .06f, f.track[0][1] = .94f, f.track[1][0] = .43f, f.track[1][1] = .56f;
  }
  if (k >= 43) f.mark = k < 54 ? .6f : 1;
  if (k >= 45) {
    static constexpr float kGrow[5][2] = {{.42f, .5f}, {.4f, .56f}, {.24f, .76f}, {0, .93f}, {.02f, .98f}};
    if (k < 55) f.foot[0] = kGrow[(k - 45) / 2][0], f.foot[1] = kGrow[(k - 45) / 2][1];
    else whole(f.foot);
  }
  if (k >= 51) f.fill = share;
  if (k >= 55) f.sides = f.panel = 1;
  if (k == 49 || k == 50 || k == 53 || k == 56 || k == 57) f.icon = f.words = f.small = f.mark = 0;
  return f;
}

Frame leaving(int k) {
  Frame f = coming(kBuilt, 1);
  if (k < 4) return f;
  f.red = true;
  f.small = f.fill = 0;
  if (k >= 18 && k < 32) f.words = 0;                       // the empty box
  if ((k >= 32 && k < 46) || (k >= 60 && k < 74)) f.fill = 1;  // the top flares
  if (k >= 46 && k < 60) f.icon = 0;
  if (k >= 50 && k < 60) f.words = 0;
  if (k >= 50) f.panel = k < 54 ? .65f : k < 60 ? .3f : 0, f.sides = k < 54 ? .65f : 0;
  if (k < 74) return f;
  f.icon = 0;
  if (k < 82) {
    f.track[0][0] = .38f, f.track[0][1] = .62f, f.track[1][0] = .02f, f.track[1][1] = .97f;
  } else if (k < 90) {
    f.words = 0, f.mark = .3f;
    f.track[0][0] = .49f, f.track[0][1] = .51f, f.track[1][0] = .38f, f.track[1][1] = .62f;
    f.foot[0] = .03f, f.foot[1] = .97f;
  } else {
    f.mark = 0;
    f.track[0][1] = f.track[0][0], f.track[1][0] = .49f, f.track[1][1] = .51f;
    f.foot[0] = .38f, f.foot[1] = .62f;
  }
  return f;
}

// ---- the PC

// How far a join has come cannot be known, so this only creeps, and stalls now and
// then as the trace's bar does.
int creep(uint32_t ms) {
  const uint32_t in = ms % 4000;
  const float t = ms - in + min(in * 8 / 7.0f, 4000.0f);
  return static_cast<int>(95 * (1 - expf(-t / 9000)));
}

// The red bar's per cent, -1 with none; sets what it says, or why there is no PC.
int linkNow(wlan::State air) {
  static int was = -1;
  static uint32_t since = 0, from = 0;
  const bool stopped = g.v->up && g.v->haveSnap && g.v->stale;
  g_lost = "";
  if (g.m.linked) {
    was = -1;
    return -1;
  }
  const int now = stopped ? 99 : static_cast<int>(air);
  if (now != was) since = g.ms;
  if (was < 0) from = g.ms;
  was = now;
  const uint32_t waited = g.ms - since;
  if (stopped) g_lost = "OVERLAY NOT ANSWERING";
  else if (store::num(store::Num::Carrier) == store::kBle) {  // no WiFi on purpose
    if (waited >= kJoinMs) g_lost = "PC AWAY";
    else g_title = "SYNCING WITH PC";
  } else switch (air) {
    case wlan::State::Connecting:
      if (waited >= kJoinMs) g_lost = "WIFI NOT ANSWERING";
      else g_title = "CONNECTING";
      break;
    case wlan::State::Joined:
      if (waited >= kSyncMs) g_lost = "PC AWAY";
      else g_title = "SYNCING WITH PC";
      break;
    case wlan::State::None: g_lost = "NO WIFI SET"; break;
    case wlan::State::WrongPassword: g_lost = "WIFI: WRONG PASSWORD"; break;
    case wlan::State::NoNetwork: g_lost = "WIFI NOT FOUND"; break;
    case wlan::State::NoAddress: g_lost = "WIFI: NO ADDRESS"; break;
  }
  if (!*g_lost) return creep(g.ms - from);
  from = g.ms;  // the next bar begins anew
  return -1;
}

// ---- the parts

float along(float share) { return X(kLeft + (kRight - kLeft) * share); }

void rule(lv_layer_t* l, float y, const float (&s)[2], uint32_t rgb, float a) {
  if (s[1] > s[0] && a > 0) pen::line(l, {along(s[0]), Y(y)}, {along(s[1]), Y(y)}, 1.4f, rgb, op(a));
}

void word(lv_layer_t* l, const char* s, const lv_font_t* f, float x, float y, uint32_t rgb, float a, Al al = Al::Left) {
  pen::text(l, s, f, X(x) + 1, Y(y) + 1, kShade, al, op(.7f * a));
  pen::text(l, s, f, X(x), Y(y), rgb, al, op(a));
}

// The notice's box: a square whose foot steps up at its right, over a small arrow.
void notice(lv_layer_t* l, float dx, float a, float ghost) {
  static constexpr Pt kBox[6] = {{0, 0}, {36, 0}, {36, 31.6f}, {20.5f, 31.6f}, {14.7f, 36.7f}, {0, 36.7f}};
  const auto at = [dx](Pt p, float k) {
    return Pt{X(695.4f + dx + 18 + (p.x - 18) * k), Y(701 + 18 + (p.y - 18) * k)};
  };
  Pt p[6];
  if (ghost > 0) {
    for (int i = 0; i < 6; i++) p[i] = at(kBox[i], ghost);
    pen::loop(l, p, 6, 1, kLine, op(.5f * (1.8f - ghost) / .6f));
  }
  for (int i = 0; i < 6; i++) p[i] = at(kBox[i], 1);
  const Pt upper[4] = {p[0], p[1], p[2], at({0, 31.6f}, 1)}, lower[4] = {upper[3], p[3], p[4], p[5]};
  pen::poly(l, upper, 4, kGlass, op(.6f * a));
  pen::poly(l, lower, 4, kGlass, op(.6f * a));
  pen::loop(l, p, 6, 1.5f, kInk, op(a));
  const Pt arrow[3] = {at({15.6f, 38.8f}, 1), at({20.5f, 33.6f}, 1), at({25.6f, 38.8f}, 1)};
  pen::poly(l, arrow, 3, kInk, op(a));
  pen::line(l, at({18.4f, 6}, 1), at({18.4f, 20}, 1), 2.4f, kInk, op(a));
  const Pt dot = at({18.4f, 25.1f}, 1);
  pen::disc(l, dot.x, dot.y, 1.9f, kInk, op(a));
}

// The warning at the end, and of the red bar: a triangle, thicker at its corners.
void warning(lv_layer_t* l, float dx, float a) {
  const Pt kTri[3] = {{X(714 + dx), Y(698.5f)}, {X(737 + dx), Y(737.5f)}, {X(691 + dx), Y(737.5f)}};
  pen::loop(l, kTri, 3, 5.5f, kDoneInk, op(.2f * a));
  pen::loop(l, kTri, 3, 2.2f, kDoneInk, op(a));
  for (int i = 0; i < 3; i++) {
    const Pt c = kTri[i];
    for (int j = 1; j < 3; j++) {
      const Pt to = kTri[(i + j) % 3];
      pen::line(l, c, {pen::mix(c.x, to.x, .24f), pen::mix(c.y, to.y, .24f)}, 3.4f, kDoneInk, op(a));
    }
  }
  pen::line(l, {X(714 + dx), Y(712)}, {X(714 + dx), Y(726)}, 2.4f, kDoneInk, op(a));
  pen::disc(l, X(714 + dx), Y(731), 1.8f, kDoneInk, op(a));
}

void protocol(lv_layer_t* l, uint32_t rgb, float a) {
  pen::line(l, {X(1209.5f), Y(719.5f)}, {X(1209.5f), Y(kFoot)}, 1.4f, rgb, op(.8f * a));
  static constexpr float kBars[4][4] = {
      {706.2f, 710.2f, 714.1f, 717.6f}, {707.6f, 713}, {710.2f, 715.9f}, {706.2f, 709.4f, 713.4f, 717.6f}};
  for (int c = 0; c < 4; c++) {
    const float x = X(1214.5f + 9.6f * c);
    for (float y : kBars[c]) {
      if (y > 0) pen::line(l, {x, Y(y)}, {x + 9.4f * kScale, Y(y)}, 1.1f, rgb, op(.6f * a));
    }
  }
  pen::text(l, "PROTOCOL", &font_nums, X(1214.5f), Y(725.5f), rgb, Al::Left, op(.75f * a));
  pen::text(l, "6520-A44", &font_nums, X(1214.5f), Y(733.5f), rgb, Al::Left, op(.75f * a));
}

void filled(lv_layer_t* l, float share, uint32_t rgb) {
  const float x = along(0), w = along(share) - x, top = Y(696), h = 4;
  if (w < 1) return;
  for (int i = 8; i > 0; i--) {  // its glow, a row at a time
    const float k = 1 - i / 9.0f;
    pen::fill(l, x, top - i, w, 1, rgb, op(.42f * k * k));
    pen::fill(l, x, top + h - 1 + i, w, 1, rgb, op(.42f * k * k));
  }
  pen::fill(l, x, top, w, h, rgb);
}

}  // namespace

// `landed` counts the packs that have been taken in: one more as the bar ends
// says that it was not broken off.
void transferTick(uint32_t landed, wlan::State air) {
  const char* title = g_title;
  const int link = linkNow(air), now = link >= 0 ? link : g.v->receiving;
  if (now >= 0 && (g_last < 0 || g_link != (link >= 0))) {
    g_link = link >= 0;
    g_on = true;
    g_done = false;
    g_from = g.ms;
    g_step = -1;
    glass::dirty(glass::Base);  // the chats leave
  } else if (now < 0 && g_last >= 0) {
    g_done = g_link ? g.m.linked : landed != g_landed;
    g_on = g_done;
    g_doneAt = g.ms;
    g_step = -1;
    glass::dirty(glass::Base);
  }
  const bool more = now >= 0 && (now != g_last || title != g_title);
  g_last = now;
  if (now >= 0 || !g_on) g_landed = landed;
  if (!g_on) return;
  const int step = frameOf(g_done ? g_doneAt : g_from);
  if (g_done && step >= kGone) {
    g_on = false;
    glass::dirty(glass::Base);
    return;
  }
  const bool under = g_link && (saying() || lineOn()), turned = under != g_under;
  g_under = under;
  const bool moves = step != g_step && (g_done || g_step < kBuilt);
  g_step = step;
  if (moves || more || turned) glass::dirty(glass::Base, kArea);
}

bool transferOn() { return g_on; }
bool taking() { return g_on && !g_link; }
const char* linkLost() { return g_lost; }

void drawTransfer(lv_layer_t* l) {
  if (!g_on || g_under || !pen::touches(l, kArea)) return;
  Frame f = g_done ? leaving(g_step) : coming(g_step, g_last / 100.0f);
  const bool ends = f.red;
  if (g_link) f.red = true;
  if (g_link && !ends) f.panel = f.ghost = 0;  // it has no ground until COMPLETED
  const uint32_t line = f.red ? kDoneLine : kLine, ink = f.red ? kDoneInk : kInk;
  if (f.panel > 0) {
    pen::fill(l, X(kLeft), Y(kTop), (kRight - kLeft) * kScale, (kFoot - kTop) * f.panel * kScale, kPanel, op(.7f));
  }
  rule(l, kTop, f.track[0], line, .8f * f.lines);
  rule(l, kLid, f.track[1], line, .8f * f.lines);
  rule(l, kFoot, f.foot, line, .8f);
  if (f.sides > 0) {
    for (float x : {kLeft, kRight}) {
      pen::line(l, {X(x), Y(kTop)}, {X(x), Y(kTop + (kFoot - kTop) * f.sides)}, 1.4f, line, op(.8f));
    }
  }
  if (f.fill > 0) filled(l, f.fill, f.red ? kDoneFill : kFill);
  if (f.mark > 0) protocol(l, line, f.mark);
  if (f.icon > 0) {
    if (f.red) warning(l, f.dx, f.icon);
    else notice(l, f.dx, f.icon, f.ghost);
  }
  if (f.words > 0 && ends) {
    for (int i = 0; i < 8; i++) {
      const float t = i * static_cast<float>(M_PI) / 4;
      pen::text(l, "COMPLETED", &font_xs, X(771) + 2.5f * cosf(t), Y(729) + 2.5f * sinf(t), kDoneFill, Al::Left, op(.1f));
    }
    word(l, "COMPLETED", &font_xs, 771, 729, ink, f.words);
  } else if (f.words > 0) {
    word(l, g_link ? g_title : "<<<TRANSFERRING DATA>>>", &font_s, 771 + f.dx, 729, ink, f.words);
  }
  if (f.small > 0) {
    char t[28];
    snprintf(t, sizeof(t), "%s %d %%", g_link ? "CURRENT PROGRESS" : "UPLOADING", g_done ? 100 : max(g_last, 0));
    word(l, t, &font_head, 772 + f.dx, 758, ink, f.small);
    word(l, "CONNECTION 155.608.887", &font_nums, 1258 + f.dx * .3f, 756, ink, f.small, Al::Right);
  }
}

}  // namespace hud
