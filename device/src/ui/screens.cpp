#include "screens.h"

#include <Arduino.h>
#include <esp_timer.h>
#include <lvgl.h>

#include "../link/cable.h"
#include "../link/mem.h"
#include "../link/seal.h"
#include "../link/tcp.h"
#include "../m0/hw.h"
#include "../m0/ui.h"
#include "../skin/player.h"
#include "../sys/chime.h"
#include "../sys/log.h"
#include "../sys/nvs.h"
#include "../sys/ota.h"
#include "../sys/trace.h"
#include "glass.h"
#include "hud.h"
#include "kit.h"
#include "pen.h"
#include "rest.h"

// Everything sits inside a circle of radius 225 about the centre: offsets
// below are from the centre, and a width is under the chord at its height.
namespace screens {

namespace {

namespace cable = cqlink::cable;
namespace tcp = cqlink::tcp;

constexpr uint32_t kIdleMs = 60000;  // what was opened and left alone goes back
constexpr uint32_t kFootMs = 3000;   // a refusal is news for this long
constexpr uint32_t kCableMs = 500;
constexpr float kSwipe = 60;         // a pull this long on Pair goes back
// one "last use" time serves both the dimming and a wake
static_assert(rest::kWakeMs == rest::kDimAfterMs, "a wake needs a time of its own");

enum class Scr { None, Pair, Confirm, Install, ForgetAsk, Hud };

bool g_ready = false;
bool g_chart = false;
Scr g_on = Scr::None;
tcp::View g_view{};

bool g_pairing = false;  // Pair, opened from Settings
bool g_forgetAsk = false;
// asks and reloads the user closed, while the snapshot still has them
uint32_t g_closed[1 + cqlink::kReloads] = {};
uint32_t g_askIds[1 + cqlink::kReloads] = {};  // those in the snapshot held
// the same for the cards, pruned by the cards: after a reconnect the snapshot
// is there before them
constexpr int kCardMost = cqlink::kPermits + cqlink::kAsks;
uint32_t g_cardClosed[kCardMost] = {};
uint32_t g_cardIds[kCardMost] = {};
// those the chime rang for, asks and cards: kept over a lost link, or it would
// ring for them again
uint32_t g_rung[2][kCardMost] = {};
cqlink::Cards* g_cards = nullptr;  // empty when not `g_linked`
uint32_t g_cardsSeen = 0;          // the link's number of the one held

// the model
cqlink::Snapshot* g_snap = nullptr;
bool g_linked = false;  // g_snap holds a running overlay's snapshot
uint32_t g_snaps = 0;   // the link's number of the one held
uint32_t g_seq = 0;     // the model's own: the emptying of g_snap counts too
int32_t g_waiting = -1;  // counts.waiting last seen this session, -1 before one

bool g_dark = false;
int g_plugged = -1;      // a cable is in; -1 before the first look
// the screen was dark when it went in, and is lit to say so
enum class Lit : uint8_t { No, Dark, Off };  // Off: PWR had turned the clock face off
Lit g_lit = Lit::No;
uint32_t g_refusals = 0;
uint32_t g_refusedAt = 0;  // 0: no refusal on show

struct {
  lv_obj_t* scr;
  lv_obj_t *code, *hint, *path, *back;  // `path` stands where the hint does while a code is live
} g_pair;
struct {
  lv_obj_t* scr;
  lv_obj_t *question, *yes, *no;  // the last two are the buttons' labels
} g_confirm;

// the last word on the glass before the board stops
void farewell(const char* word) {
  if (g_ready) {
    hud::show(false);
    lv_obj_t* s = kit::screen();
    kit::put(kit::label(s, &font_title, kit::kText, 0, 300), word);
    ui::setDark(false);
    lv_screen_load(s);
    lv_refr_now(nullptr);
  }
  dlog::flush();
  Serial.flush();
  delay(500);
}

void used() { lv_display_trigger_activity(lv_display_get_default()); }

void wake() {
  used();
  g_lit = Lit::No;
  ui::setDark(false);
}

// ---- moving between screens

void goBase() {
  g_pairing = false;
  g_forgetAsk = false;
  hud::home();
}

bool isCard(kit::AlertKind k) { return k == kit::AlertKind::Permit || k == kit::AlertKind::Question; }

bool closedByUser(uint32_t id) {
  for (uint32_t c : g_closed) {
    if (c == id) return true;
  }
  for (uint32_t c : g_cardClosed) {
    if (c == id) return true;
  }
  return false;
}

// It has been open: it does not open by itself again, answered or not.
void keepClosed(kit::AlertKind kind, uint32_t id) {
  if (closedByUser(id)) return;
  uint32_t* list = isCard(kind) ? g_cardClosed : g_closed;
  const int n = isCard(kind) ? kCardMost : 1 + cqlink::kReloads;
  for (int i = 0; i < n; i++) {
    if (list[i]) continue;
    list[i] = id;
    return;
  }
}

// one step back, from what is on show
void back() {
  switch (g_on) {
    case Scr::Confirm: cable::answer(false); break;
    case Scr::Install: ota::answer(false); break;
    case Scr::ForgetAsk: g_forgetAsk = false; break;
    case Scr::Pair: g_pairing = false; break;  // not paired: nowhere to go
    default: hud::back(); break;
  }
}

// What opens by itself and wakes the screen. Not a reload: on the PC it is only a box.
bool isAsk(const kit::Alert& a) { return isCard(a.kind) || a.kind == kit::AlertKind::Ask; }

// the next card or ask that has not been open yet, in that order
void nextAsk() {
  if (!g_linked || g_on != Scr::Hud || (hud::busy() && !hud::talking()) || ui::touching() || ui::dark()) return;
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(*g_snap, *g_cards, all);
  for (int i = 0; i < n; i++) {
    if (!isAsk(all[i]) || closedByUser(all[i].id)) continue;
    keepClosed(all[i].kind, all[i].id);
    hud::openAsk(all[i].kind, all[i].id);
    return;
  }
}

// ---- buttons and hooks

void decide(bool yes) {
  if (g_on == Scr::ForgetAsk) {
    if (yes) forget();
    g_forgetAsk = false;
    return;
  }
  if (g_on == Scr::Install) return ota::answer(yes);
  cable::answer(yes);
  if (yes) goBase();  // Pair and Settings are done with
}

void onYes(lv_event_t*) {
  if (kit::tapped()) decide(true);
}
void onNo(lv_event_t*) {
  if (kit::tapped()) decide(false);
}
// a tap asks for a new code; a swipe, whichever way, is one step back
void onPairTouch(lv_event_t*) {
  const ui::Touch& t = ui::touch();
  if (kit::tapped()) {
    if (!*cable::code()) cable::openCode();
  } else if (hypotf(t.x - t.x0, t.y - t.y0) >= kSwipe) {
    back();
  }
}

void onPairOrWifi() { g_pairing = true; }
void onForgetAsk() { g_forgetAsk = true; }
void onRestart() { restart(); }
void onPowerOff() {
  dlog::line("switched off from Settings");
  farewell("Power off");
  hw::powerOff();
  ESP.restart();  // the power chip did not do it
}

// ---- the screens

// Where the code is to be typed, as a monitor and the way there. The monitor is the
// icons' canon one, on a box of 10 by 10, in the HUD's cyan.
lv_obj_t* pairPath(lv_obj_t* parent) {
  constexpr int kIcon = 26, kGap = 12;
  const char* const way = "Settings > Desk device";  // font_text has no single angle quote
  lv_obj_t* box = kit::bare(parent);
  lv_obj_set_size(box, kIcon + kGap + pen::width(&font_text, way), lv_font_get_line_height(&font_text));
  lv_obj_align(box, LV_ALIGN_CENTER, 0, 80);
  lv_obj_t* text = lv_label_create(box);
  lv_obj_set_style_text_font(text, &font_text, 0);
  lv_obj_set_style_text_color(text, lv_color_hex(kit::kText), 0);
  lv_label_set_text_static(text, way);
  lv_obj_set_pos(text, kIcon + kGap, 0);

  // The pen writes rows as long as the glass is wide, so the picture's are that long
  // too. It is drawn once, on the screen's black.
  constexpr uint32_t kStride = glass::kN * 4, kBytes = kStride * kIcon;
  static lv_draw_buf_t pic;
  auto* const px = static_cast<uint32_t*>(cqlink::psAlloc(kBytes));
  if (!px) return box;  // the words say it alone
  for (uint32_t i = 0; i < kBytes / 4; i++) px[i] = 0xFF000000;
  lv_draw_buf_init(&pic, kIcon, kIcon, LV_COLOR_FORMAT_ARGB8888, kStride, px, kBytes);
  lv_layer_t l{};
  l.draw_buf = &pic;
  l.buf_area = l._clip_area = {0, 0, kIcon - 1, kIcon - 1};
  constexpr float k = kIcon / 10.0f;
  const pen::Pt frame[] = {{.6f * k, 1.2f * k}, {9.4f * k, 1.2f * k}, {9.4f * k, 5.8f * k}, {8.2f * k, 7 * k}, {.6f * k, 7 * k}};
  const pen::Pt glassIn[] = {{1.8f * k, 2.4f * k}, {8.2f * k, 2.4f * k}, {8.2f * k, 5.3f * k}, {7.7f * k, 5.8f * k},
                             {1.8f * k, 5.8f * k}};
  const pen::Pt foot[] = {{3 * k, 8 * k}, {7 * k, 8 * k}, {7 * k, 9.1f * k}, {3 * k, 9.1f * k}};
  pen::poly(&l, frame, 5, pen::kCyan);
  pen::poly(&l, glassIn, 5, 0x000000);
  pen::poly(&l, foot, 4, pen::kCyan);
  lv_image_set_src(lv_image_create(box), &pic);
  return box;
}

void build() {
  g_pair.scr = kit::screen();
  lv_obj_add_event_cb(g_pair.scr, onPairTouch, LV_EVENT_CLICKED, nullptr);
  kit::put(kit::label(g_pair.scr, &font_title, kit::kDim, -120, 200), "chatq");
  g_pair.code = kit::label(g_pair.scr, &font_digits, kit::kText, -10, 360);
  lv_obj_set_style_text_letter_space(g_pair.code, 8, 0);
  g_pair.hint = kit::label(g_pair.scr, &font_text, kit::kDim, 80, 330);
  g_pair.path = pairPath(g_pair.scr);
  g_pair.back = kit::label(g_pair.scr, &font_text, kit::kDim, 165, 220);

  g_confirm.scr = kit::screen();
  g_confirm.question = kit::label(g_confirm.scr, &font_title, kit::kText, -70, 330);
  g_confirm.no = kit::button(g_confirm.scr, "Decline", -84, 75, 150, 80, onNo);
  g_confirm.yes = kit::button(g_confirm.scr, "Accept", 84, 75, 150, 80, onYes);

  if (!hud::build({onPairOrWifi, onForgetAsk, onRestart, onPowerOff})) Serial.println("hud: no memory");
}

lv_obj_t* objectOf(Scr s) {
  switch (s) {
    case Scr::Pair: return g_pair.scr;
    case Scr::Confirm:
    case Scr::Install:
    case Scr::ForgetAsk: return g_confirm.scr;
    default: return nullptr;  // the HUD draws past LVGL
  }
}

// Long without use. By the device's own setting that is all; by the PC's, also
// nothing going on there.
bool quiet() {
  if (g_on == Scr::Pair && *cable::code()) return false;  // it is being typed at the PC
  const int own = store::num(store::Num::Rest);
  if (own >= 0) return own && lv_display_get_inactive_time(nullptr) >= static_cast<uint32_t>(own) * 60000u;
  if (g_view.rest <= 0 || lv_display_get_inactive_time(nullptr) < static_cast<uint32_t>(g_view.rest) * 60000u) {
    return false;
  }
  const cqlink::Counts& n = g_view.counts;
  return !g_linked || !(n.waiting || n.busy || n.running || n.needsInput);
}

// The clock face stands in for a dark screen, if it is to. Not over a question that
// waits: that is what a touch is to find.
bool faceAllowed() {
  int when = store::num(store::Num::Face);
#if CHATQ_DEV
  if (hud::demoWhen >= 0) when = hud::demoWhen;
#endif
  return g_on == Scr::Hud && !hud::asking() && (when == store::kAlways || (when == store::kPlugged && g_plugged == 1));
}

// A cable that goes in says how full the battery is, on a dark screen too
void watchCable() {
  static uint32_t at = 0;
  static bool last = false;
  if (millis() - at < kCableMs) return;
  at = millis();
  const bool in = hw::supply().in, sure = in == last;  // twice: one read may fail
  last = in;
  if (!sure || in == g_plugged) return;
  const bool first = g_plugged < 0;
  g_plugged = in;
  const bool rested = hud::resting();
  if (!in || first || g_on != Scr::Hud || !hud::charge() || !ui::dark()) return;
  ui::setDark(false);
  g_dark = false;  // that was no use of it
  g_lit = rested ? Lit::Off : Lit::Dark;
}

Scr wanted() {
  if (cable::asking() != cable::Ask::None) return Scr::Confirm;
  if (char fw[16]; ota::asking(fw)) return Scr::Install;
  if (g_forgetAsk) return Scr::ForgetAsk;
  if (g_pairing) return Scr::Pair;
  return store::paired() ? Scr::Hud : Scr::Pair;
}

void show(Scr s) {
  // a code lives while its screen does, the question over it included
  if (s == Scr::Pair && g_on != Scr::Pair && g_on != Scr::Confirm) cable::openCode();
  if (s != Scr::Pair && s != Scr::Confirm) cable::closeCode();
  if (s == Scr::Confirm || s == Scr::Install) wake();  // it waits for a tap
  // a finger already down must not act on what has just appeared under it
  for (lv_indev_t* in = lv_indev_get_next(nullptr); in; in = lv_indev_get_next(in)) lv_indev_wait_release(in);
  g_on = s;
  hud::show(s == Scr::Hud);
  if (s == Scr::Hud) return;
  lv_screen_load(objectOf(s));
  lv_obj_invalidate(objectOf(s));  // the HUD or a test picture was drawn past LVGL
}

void fillConfirm() {
  char q[sizeof(g_view.host) + 40];
  if (char fw[16]; g_on == Scr::Install) {
    if (!ota::asking(fw)) return;  // answered a moment ago
    snprintf(q, sizeof(q), "Install firmware %s?", fw);
    kit::put(g_confirm.question, q);
    kit::put(g_confirm.yes, "Install");
    kit::put(g_confirm.no, "Not now");
    return;
  }
  switch (cable::asking()) {
    case cable::Ask::Pair: snprintf(q, sizeof(q), "Pair with %s?", cable::askName()); break;
    case cable::Ask::Replace: snprintf(q, sizeof(q), "Replace the pairing with %s?", cable::askName()); break;
    case cable::Ask::Wifi: snprintf(q, sizeof(q), "Join WiFi %s?", cable::askName()); break;
    default: strlcpy(q, "Forget this PC?", sizeof(q)); break;
  }
  const bool forgetting = g_on == Scr::ForgetAsk;
  kit::put(g_confirm.question, q);
  kit::put(g_confirm.yes, forgetting ? "Forget" : "Accept");
  kit::put(g_confirm.no, forgetting ? "Cancel" : "Decline");
}

void fill(const kit::Model& m, const char* foot) {
  switch (g_on) {
    case Scr::Pair:
      kit::put(g_pair.code, cable::code());
      kit::put(g_pair.hint, *cable::code() ? "" : "Tap for a new code");
      kit::show(g_pair.path, *cable::code());
      kit::put(g_pair.back, g_pairing ? "Swipe to go back" : "");  // not paired: nowhere to go
      break;
    case Scr::Confirm:
    case Scr::Install:
    case Scr::ForgetAsk: fillConfirm(); break;
    case Scr::Hud: hud::tick(m, g_view, foot); break;
    default: break;
  }
}

// ---- the model

// forget the closed ones that are no longer there, so that the list never fills
void prune(uint32_t* closed, int count) {
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(*g_snap, *g_cards, all);
  for (int k = 0; k < count; k++) {
    bool there = false;
    for (int i = 0; i < n; i++) there = there || all[i].id == closed[k];
    if (!there) closed[k] = 0;
  }
}

// one that has just come lights the screen, also when it waits its turn
void wakeForAsks(bool cards) {
  uint32_t* ids = cards ? g_cardIds : g_askIds;
  const int most = cards ? kCardMost : 1 + cqlink::kReloads;
  uint32_t now[kCardMost] = {};
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(*g_snap, *g_cards, all);
  int count = 0;
  bool came = false, ring = false;
  for (int i = 0; i < n; i++) {
    if (!isAsk(all[i]) || isCard(all[i].kind) != cards) continue;
    bool known = false;
    for (int k = 0; k < most; k++) known = known || ids[k] == all[i].id;
    came = came || !(known || closedByUser(all[i].id));
    bool rung = false;
    for (const uint32_t id : g_rung[cards]) rung = rung || id == all[i].id;
    ring = ring || !(rung || closedByUser(all[i].id));
    now[count++] = all[i].id;
  }
  memcpy(ids, now, most * sizeof(uint32_t));
  memcpy(g_rung[cards], now, sizeof(now));
  if (came) wake();
  if (ring) chime::play(store::num(store::Num::Chime));
}

void takeCards() {
  if (g_linked && g_view.cards != g_cardsSeen) {
    g_cardsSeen = g_view.cards;
    uint32_t n = 0;
    const bool have = tcp::cards(*g_cards, n);
    if (have) g_cardsSeen = n;
    else memset(g_cards, 0, sizeof(*g_cards));
    g_seq++;
    if (!have) return;
#if CHATQ_DEV
    trace::note("cards");
#endif
    prune(g_cardClosed, kCardMost);
    wakeForAsks(true);
  } else if (!g_linked && g_cardsSeen) {
    memset(g_cards, 0, sizeof(*g_cards));
    memset(g_cardIds, 0, sizeof(g_cardIds));
    g_cardsSeen = 0;
    g_seq++;
  }
}

void takeSnapshot() {
  const bool linked = g_view.up && g_view.haveSnap && !g_view.stale;
  if (linked && (!g_linked || g_view.snaps != g_snaps)) {
    uint32_t n = 0;
    if (tcp::snapshot(*g_snap, n)) {
      g_snaps = n;
#if CHATQ_DEV
      trace::note("snapshot");
#endif
      g_linked = true;
      g_seq++;
      prune(g_closed, 1 + cqlink::kReloads);
      wakeForAsks(false);
    }
  } else if (!linked && g_linked) {
    memset(g_snap, 0, sizeof(*g_snap));
    memset(g_askIds, 0, sizeof(g_askIds));
    g_linked = false;
    g_seq++;
  }

  // a reload stands 30 s, also when nothing new comes meanwhile
  if (g_linked && g_snap->reloadCount && g_snap->reloads[0].seen && g_view.haveTime &&
      g_view.utcMs + (esp_timer_get_time() - g_view.atUs) / 1000 - g_snap->reloads[0].seen >= cqlink::kReloadMs) {
    g_snap->reloadCount = 0;
    g_seq++;
  }

  // one more chat waiting wakes the screen
  if (!g_view.haveSnap) {
    g_waiting = -1;
  } else if (!g_view.stale) {
    const bool rose = g_waiting >= 0 && g_view.counts.waiting > g_waiting;
    g_waiting = g_view.counts.waiting;
    if (rose) {
      wake();
      chime::play(store::num(store::Num::Chime));
    }
  }
}

kit::Model model() {
  kit::Model m{};
  m.linked = g_linked;
  m.up = g_view.up;
  m.snap = g_snap;
  m.seq = g_seq;
  m.haveTime = g_view.haveTime;
  m.utcMs = g_view.haveTime ? g_view.utcMs + (esp_timer_get_time() - g_view.atUs) / 1000 : 0;
  m.tz = g_view.tz;
  m.cards = g_cards;
  m.timed = g_view.timed;
  return m;
}

const char* footText() {
  if (g_view.refusals != g_refusals) {
    g_refusals = g_view.refusals;
    g_refusedAt = max<uint32_t>(millis(), 1);  // never 0, nor later than now
  }
  if (g_refusedAt && millis() - g_refusedAt >= kFootMs) g_refusedAt = 0;
  return g_refusedAt ? g_view.refusal : "";
}

bool night() {
  const int from = store::num(store::Num::Night);
  if (!from || !g_view.haveTime) return false;
  const int64_t ms = g_view.utcMs + (esp_timer_get_time() - g_view.atUs) / 1000 + g_view.tz * 60000LL;
  const int hour = ms / 3600000 % 24;
  return hour >= from || hour < rest::kNightEnds;
}

// the set brightness while in use, a part of it by night and once left alone
void light() {
  int percent = hud::bright();
  if (night()) percent = percent * rest::kNightPercent / 100;
  if (hud::charging()) {
    // as it is: that is looked at
  } else if (hud::resting()) {
    percent = percent * rest::kFacePercent / 100;
  } else if (lv_display_get_inactive_time(nullptr) >= rest::kDimAfterMs) {
    percent = percent * rest::kDimPercent / 100;
  }
  percent = max(1, percent);
  hw::brightness(percent);  // writes the panel only on a change
}

// `cfg` may name the PC anew: keep it for Replace and for the time before it
void keepHost() {
  if (!g_view.up || !g_view.host[0]) return;
  store::Config c;
  store::get(c);
  if (c.paired() && strcmp(c.host, g_view.host)) store::saveHost(g_view.host);
  cqlink::wipe(&c, sizeof(c));
}

}  // namespace

void init() {
  g_snap = static_cast<cqlink::Snapshot*>(cqlink::psAlloc(sizeof(cqlink::Snapshot)));
  memset(g_snap, 0, sizeof(*g_snap));
  g_cards = static_cast<cqlink::Cards*>(cqlink::psAlloc(sizeof(cqlink::Cards)));
  memset(g_cards, 0, sizeof(*g_cards));
  build();
  g_ready = true;
}

void tick() {
  cable::tick();
  tcp::view(g_view);
  if (g_view.forgets) forget();
  if (ota::restartDue()) restart();
  keepHost();
  skin::player::wear(g_view.skin);
  if (!g_ready) return;

  if (char fw[16]; cable::asking() != cable::Ask::None || ota::asking(fw)) g_chart = false;
  if (g_chart) return;

  // lit again by PWR, BOOT or a touch that LVGL never saw: that is use
  if (g_dark && !ui::dark()) used();
  g_dark = ui::dark();
  takeSnapshot();
  takeCards();
  trace::mark("news");
  // opened from its alert, it counts as opened too
  if (hud::asking()) keepClosed(hud::askKind(), hud::askId());
  if (lv_display_get_inactive_time(nullptr) >= kIdleMs && !hud::asking() &&
      (g_forgetAsk || (g_on == Scr::Hud && hud::busy() && !hud::resting() && !hud::charging()))) {
    goBase();
  }
  // Pair waits as long as its code lives
  if (g_on == Scr::Pair && g_pairing && !*cable::code() && lv_display_get_inactive_time(nullptr) >= kIdleMs) goBase();
  watchCable();
  if (!hud::charging()) {
    const Lit lent = lv_display_get_inactive_time(nullptr) >= kCableMs ? g_lit : Lit::No;
    g_lit = Lit::No;
    const bool still = quiet(), face = still && faceAllowed();
    // a touch, BOOT or news lights it again
    if (lent == Lit::Off || ((still || lent == Lit::Dark) && !face)) ui::setDark(true);
    hud::rest(face);
  }
  nextAsk();
  const Scr s = wanted();
  if (s != g_on || (s != Scr::Hud && objectOf(s) != lv_screen_active())) show(s);
  fill(model(), footText());
  light();
}

void boot() {
  used();  // a press is use, as a touch is
  if (g_chart) {
    g_chart = false;
    return;
  }
  if (cable::asking() != cable::Ask::None) {
    cable::answer(false);
    return;
  }
  back();
}

void chart() {
  g_chart = true;
  hud::show(false);
  g_on = Scr::None;  // the chart is what LVGL shows now
  cable::closeCode();
  hw::brightness(store::bright());  // a test picture is looked at undimmed
}

void restart() {
  farewell("Restarting");
  ESP.restart();
  for (;;) {
  }
}

void forget() {
  store::forget();
  dlog::line("forgotten, restarting");
  restart();
}

}  // namespace screens
