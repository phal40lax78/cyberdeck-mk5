// Panel view's hud.h: the state, what opens over the list and how it slides, and the
// finger. hud.cpp's, without what only Character view has.
#include <math.h>

#include "../../link/mem.h"
#include "../../m0/hw.h"
#include "../../m0/ui.h"
#include "../../skin/player.h"
#include "../../skin/store.h"
#include "../../sys/nvs.h"
#include "../../sys/trace.h"
#include "../hud.h"
#include "panel.h"

namespace hud {

State g{};

namespace {

using panel::Part;

constexpr float kSlop = 24;           // less than this on the glass, 2.3 mm, is a tap: a finger that presses rolls
constexpr float kSure = 48;           // a way that means nothing is asked again until here
constexpr float kPlain = 32;          // one that is neither along nor across is a tap until here
constexpr uint32_t kNewMs = 120;      // a page as new as this was not what the finger was for
constexpr uint32_t kAskNewMs = 600;   // nor a question, whose rows act at once
constexpr uint32_t kPressMs = 600;    // longer is no tap on a permit's Deny: it is a hold, meant for the row above
constexpr uint32_t kHoldMs = 800;
constexpr uint32_t kSlideMs = 320;
constexpr float kSwipe = 60;          // a pull this long closes a page that does not follow it
constexpr float kPull = 190, kPullDown = 150;  // a page all the way open
constexpr float kFootY = 415;         // below this the rim: a pull up from there is for the settings

Hooks g_hooks{};
bool g_ready = false, g_shown = false;
cqlink::Snapshot* g_none = nullptr;
cqlink::Cards* g_noCards = nullptr;
uint32_t g_seq = UINT32_MAX;
bool g_linked = false;

// a page on its way
float g_slideFrom = 0, g_slideTo = 0;
uint32_t g_slideAt = 0;
glass::From g_side = glass::From::Right;

constexpr uint32_t kChargeMs = 3000;
bool g_rest = false;       // the clock face stands there for a dark screen
uint32_t g_chargeAt = 0;   // 0: it does not tell of a cable

// the finger
enum class Drag : uint8_t { None, Open, Roll, Scroll, Swipe, Close, Away, Usage, Dead };
uint32_t g_touches = 0;
bool g_down = false, g_strayed = false;  // strayed: it went somewhere, so no tap
bool g_leaving = false;  // it came down on a page that was closing
float g_openAt = 0;      // how much of the page was there then
Drag g_drag = Drag::None;
float g_x0 = 0, g_y0 = 0, g_x = 0, g_y = 0;
float g_hold = 0;  // the list or the usage when it began
uint32_t g_downAt = 0;   // when this saw it come, which a hold counts from
uint32_t g_fingerAt = 0;  // when it came: earlier, if a page was being drawn
Page g_downPage = Page::Main;
Part g_downPart = Part::None;          // of the list, under it then
char g_downKey[cqlink::kKeySize] = "";  // and its chat: a list may move before it lifts
char g_swipeKey[cqlink::kKeySize] = "";  // the chat last pulled aside
kit::Alert g_downAlert{};
uint32_t g_enteredAt = 0;  // when the page came up
uint32_t g_grownAt = 0;    // when the gauges grew, or were last touched since
bool g_middle = false, g_hasAllow = false;

// the list, thrown: as the settings' is
float g_speed = 0, g_lastDy = 0, g_throwTo = 0;
uint32_t g_movedAt = 0;
bool g_thrown = false;
bool g_caught = false;  // the finger stopped it: that is no tap

#if CHATQ_DEV
cqlink::Snapshot* g_demo = nullptr;
cqlink::Cards* g_demoCards = nullptr;
uint32_t g_demoSkin = 0;  // when a sample of one began to arrive
uint32_t g_demoLanded = 0;
int g_demoAir = -1;  // no PC, and the WiFi in this state
bool g_demoFace = false;  // the clock face, whatever screens.cpp says
uint32_t g_slowest = 0;  // from one tick to the next
#endif

glass::Draw drawOf(Page p) {
  switch (p) {
    case Page::Alerts: return drawAlerts;
    case Page::Ring: return panel::drawUsageCards;
    case Page::Card: return drawCard;
    case Page::Settings: return drawSettings;
    case Page::Ask: return drawAsk;
    case Page::Permit:
    case Page::Question: return drawAnswer;
    case Page::Talk: return panel::drawRowMenu;
    case Page::Face: return drawFace;
    default: return nullptr;
  }
}

glass::From sideOf(Page p) {
  switch (p) {
    case Page::Ring: return glass::From::Ten;
    case Page::Settings: return glass::From::Bottom;
    default: return glass::From::Right;
  }
}

void slide(float to) {
  g_slideFrom = g.open;
  g_slideTo = to;
  g_slideAt = g.ms;
  if (!g.anim) g.open = to;
}

void gone();

void close() {
  if (g.page == Page::Usage) gone();  // it shrinks by itself
  else if (g.page != Page::Main && g_slideTo != 0) slide(0);  // asked for at every pass, it goes once
}

// What has changed on the page is to be drawn again; what it was for is gone: closed.
void tickPage() {
  bool there = true;
  switch (g.page) {
    case Page::Alerts: alertsTick(); break;
    case Page::Ring: panel::usageCardsTick(); break;
    case Page::Card: there = cardTick(); break;
    case Page::Settings: settingsTick(); break;
    case Page::Ask: there = askTick(); break;
    case Page::Permit:
    case Page::Question: there = answerTick(); break;
    case Page::Talk: there = panel::rowMenuTick(); break;
    case Page::Face: faceTick(); break;
    default: break;
  }
  if (!there) close();
}

void gone() {
  if (g.page == Page::Card) cardClose();
  if (g.page == Page::Talk) panel::swipeShut();  // the row springs back as its menu goes, as on the PC
  g.page = Page::Main;
  g.open = g_slideFrom = g_slideTo = 0;
  g.held = 0;
}

// Puts a page over the main screen, or in place of the one that is there.
void enter(Page p) {
  if ((g.page == Page::Talk || g.page == Page::Usage) && p != g.page) gone();  // so that `p` comes from its side
  if (g.page == Page::Card && p != Page::Card) cardClose();
  if (g.page == Page::Main) {
    g.open = 0;
    g_side = sideOf(p);
  }
  g.page = p;
  g.held = 0;
  g_enteredAt = millis();
  if (p == Page::Alerts) alertsOpen();
  if (p == Page::Ring) panel::usageOpen();
  glass::painter(glass::Over, drawOf(p));
  tickPage();  // now, or it would find all of it changed after it is drawn
}

// What `p` shows is set before this.
void open(Page p) {
  enter(p);
  slide(1);
  g_slideAt = g_enteredAt = millis();
}

// at once, with no slide
void openNow(Page p) {
  enter(p);
  g_side = glass::From::Right;
  g.open = g_slideFrom = g_slideTo = 1;
}

// The clock face goes at once. A finger that is there has done its work with that.
void faceGone() {
  g_rest = false;
  g_chargeAt = 0;
#if CHATQ_DEV
  g_demoFace = false;
#endif
  g_down = false;
  g_touches = ui::touch().count;
  if (g.page == Page::Face) gone();
}

// the PC is asked for fresh figures
void askUsage() {
  if (g.m.linked) cqlink::tcp::act("usage-ask", "", "");
}

// the gauge, grown in its place: the first, which is the one at the rim
void openUsage() {
  enter(Page::Usage);
  g.open = g_slideFrom = g_slideTo = 1;
  g.usage = g.usageAt = 0;
  g_grownAt = g.ms;
  askUsage();
}

// all the usage, in from the gauges
void pullUsage() {
  enter(Page::Ring);
  g_drag = Drag::Open;
}

void openCard(int row) {
  cardOpen(row);
  open(Page::Card);
}

// the card shows a question that can be seen nowhere else on the board just now
uint32_t cardAsks() { return g.page == Page::Card ? choiceAlert() : 0; }

bool answering() { return g.page == Page::Permit || g.page == Page::Question; }

// a note's words are all under it already
void openAlert(const kit::Alert& a) {
  if (a.kind != kit::AlertKind::Note) openAsk(a.kind, a.id);
}

// with no PC the list, the gauges and the notes are not there
bool away() { return panel::linkLost() || transferOn(); }

int rowOf(const char* key) {
  if (!*key) return -1;
  for (int i = 0; i < chats(); i++) {
    if (!strcmp(snap().rows[i].key, key)) return i;
  }
  return -1;
}

// ---- the finger

// pulled from where it came down toward the middle, more than along the rim
bool inward(float dx, float dy, float least = 0.5f) {
  const float rx = kC - g_x0, ry = kC - g_y0;
  return dx * rx + dy * ry > least * hypotf(dx, dy) * hypotf(rx, ry);
}

// past an end it gives a little
float giving(float to, float in) { return in + constrain((to - in) * 0.3f, -16.0f, 16.0f); }

void judgeMain(float dx, float dy) {
  const float ax = fabsf(dx), ay = fabsf(dy);
  const bool noPc = away();
  const Part part = noPc || g_downPage != Page::Main ? Part::None : g_downPart;
  const bool rim = !noPc && part == Part::None && inward(dx, dy);
  if (rim && -dx > ay && panel::onNotes(g_x0, g_y0)) {
    enter(Page::Alerts);
    g_drag = Drag::Open;
  } else if (rim && snap().usageCount && panel::onGauges(g_x0, g_y0)) {
    pullUsage();
  } else if (ax > ay) {
    g_drag = Drag::Dead;
    if (part == Part::None) return;
    // a tile goes aside under the finger; an open one goes shut
    if (dx > 0) {
      panel::swipeShut();
    } else if (!panel::swipeOpen() || strcmp(g_downKey, g_swipeKey)) {
      strlcpy(g_swipeKey, g_downKey, sizeof(g_swipeKey));
      g_drag = Drag::Swipe;
    }
  } else if (dy < 0 && (noPc || g_y0 > kFootY || (part == Part::None && listIn(1e6f) <= 0 && g.list >= 0))) {
    settingsOpen();  // from the rim at the foot, or from under a list that ends on the glass
    enter(Page::Settings);
    g_drag = Drag::Open;
  } else if (!noPc && panel::onList(g_x0, g_y0)) {
    g_drag = Drag::Roll;
    g_hold = g.list;
    g_speed = g_lastDy = 0;
    g_movedAt = g.ms;
  } else {
    g_drag = Drag::Dead;
  }
}

void judge(float dx, float dy) {
  const float ax = fabsf(dx), ay = fabsf(dy);
  switch (g.page) {
    case Page::Main: judgeMain(dx, dy); return;
    case Page::Alerts:  // up and down scrolls; back the way it came, to the right, closes
      g_drag = ay >= ax ? Drag::Scroll : dx > 0 ? Drag::Close : Drag::Dead;
      panel::pageHold();
      return;
    case Page::Ring:  // the same, back to the left
      g_drag = -dx > ay ? Drag::Close : ay > ax ? Drag::Scroll : Drag::Dead;
      panel::pageHold();
      return;
    case Page::Usage:  // along the rim; well in from it is for the page of all
      if (inward(dx, dy, 0.8f)) return pullUsage();
      g_drag = snap().usageCount > 1 ? Drag::Usage : Drag::Dead;
      g_hold = g.usage;
      return;
    case Page::Card:
      if (ay > ax) g_drag = Drag::Scroll;
      else g_drag = dx > 0 ? Drag::Close : Drag::Dead;
      cardHold();
      return;
    case Page::Settings:
      // a thumb's way up or down is askew, so the list has all that is not well across
      if (dy > ax && settingsPulls(g_x0, g_y0, true)) g_drag = Drag::Close;
      else if (ay > 0.6f * ax) g_drag = Drag::Scroll;
      else g_drag = settingsPulls(g_x0, g_y0, false) ? Drag::Away : Drag::Dead;
      settingsHold();
      return;
    case Page::Ask: g_drag = Drag::Away; return;
    case Page::Permit:
    case Page::Question:  // up and down over the text reads it; anything else leaves
      g_drag = ay > ax && answerScrolls(g_y0) ? Drag::Scroll : Drag::Away;
      answerHold();
      return;
    case Page::Talk:  // the same, over its rows
      g_drag = ay > ax && panel::rowMenuScrolls(g_y0) ? Drag::Scroll : Drag::Away;
      panel::rowMenuHold();
      return;
    default: g_drag = Drag::Dead; return;
  }
}

// how far a pull has come, 0 to 1
float pulled(float dx, float dy) {
  float d = -dx / kPull;
  if (g_side == glass::From::Ten) d = dx / kPull;
  else if (g_side == glass::From::Bottom) d = -dy / kPullDown;
  return constrain(g_drag == Drag::Close ? 1 + d : d, 0.0f, 1.0f);
}

void moved(float dx, float dy) {
  switch (g_drag) {
    case Drag::Open:
    case Drag::Close:
      g.open = g_slideTo = pulled(dx, dy);
      g_slideFrom = g.open;
      break;
    case Drag::Roll: {
      const float to = g_hold - dy;
      if (const uint32_t ms = g.ms - g_movedAt; ms >= 15) {
        g_speed = pen::mix(g_speed, (g_lastDy - dy) * 1000 / ms, 0.5f);
        g_lastDy = dy;
        g_movedAt = g.ms;
      }
      panel::listTo(giving(to, listIn(to)));
      break;
    }
    case Drag::Usage: {
      // up the rim brings the next gauge in, down it the one before
      const float to = g_hold + turned(g_x0, g_y0, dx, dy) * kTurn / kNext;
      const float in = constrain(to, 0.0f, max(0, snap().usageCount - 1));
      g.usage = in + constrain((to - in) * 0.3f, -0.12f, 0.12f);
      break;
    }
    case Drag::Swipe: {
      const int row = rowOf(g_swipeKey);
      if (row < 0) g_drag = Drag::Dead;
      else panel::swipeTo(row, min(dx, 0.0f));
      break;
    }
    case Drag::Scroll:
      if (g.page == Page::Card) cardScroll(dy);
      else if (g.page == Page::Alerts || g.page == Page::Ring) panel::pageScroll(dy);
      else if (answering()) answerScroll(dy);
      else if (g.page == Page::Talk) panel::rowMenuScroll(dy);
      else settingsScroll(dy);
      break;
    default: break;
  }
}

void lifted(float dx, float dy) {
  switch (g_drag) {
    case Drag::Open:
      slide(g.open > 0.2f ? 1 : 0);
      if (g.page == Page::Ring && g_slideTo > 0) askUsage();
      break;
    case Drag::Close: slide(g.open < 0.8f ? 0 : 1); break;
    case Drag::Away:
      if (hypotf(dx, dy) >= kSwipe) close();
      break;
    case Drag::Roll:
      if (g.anim && fabsf(g_speed) >= 150) {
        g_throwTo = roundf(listIn(g.list + g_speed * 0.35f));
        g_thrown = true;
      }
      break;
    case Drag::Usage: {
      const float by = turned(g_x0, g_y0, dx, dy);
      if (fabsf(by) < 8) break;
      // a short quick one goes one on, a long one as far as it went
      const int to = lroundf(g.usage), last = max(0, snap().usageCount - 1);
      g.usageAt = constrain(by > 0 ? max(g.usageAt + 1, to) : min(g.usageAt - 1, to), 0, last);
      break;
    }
    case Drag::Swipe: panel::swipeLet(); break;
    case Drag::Scroll:
      if (g.page == Page::Settings) settingsThrow();
      if (g.page == Page::Alerts || g.page == Page::Ring) panel::pageThrow();
      break;
    default: break;
  }
}

// the finger is there no more for this, and it was no tap
void letGo() {
  if (!g_down) return;
  g_down = false;
  g.held = 0;
  g_speed = 0;
  settingsLet();
  choiceCancel();
  choiceUp();
  lifted(0, 0);
}

// What a finger that comes down is on, by name: what it does as it lifts is for that.
void aim(float x, float y) {
  // a page more than half closed: tapped() gives the tap to the main screen
  const Page page = g_leaving && g.open < 0.5f ? Page::Main : g.page;
  g_downPage = page;
  g_downPart = Part::None;
  g_downKey[0] = 0;
  g_downAlert = {};
  if (page == Page::Main && !away()) {
    int row = -1;
    const Part part = panel::partAt(x, y, row);
    if (part == Part::None || !isChat(row)) return;
    g_downPart = part;
    strlcpy(g_downKey, snap().rows[row].key, sizeof(g_downKey));
  } else if (page == Page::Alerts) {
    kit::Alert a;
    if (panel::alertPressed(x, y, a)) g_downAlert = a;
  }
}

void tappedMain(float x, float y) {
  const int row = rowOf(g_downKey);
  if (panel::swipeOpen()) {
    if (g_downPart == Part::Menu && row >= 0) {
      panel::rowMenuOpen(row);
      open(Page::Talk);
    } else if (g_downPart == Part::Bin && row >= 0) {
      if (!panel::canDelete(snap().rows[row])) return;
      cqlink::tcp::act("delete", g_downKey, "");
      panel::swipeShut();
    } else {
      panel::swipeShut();
    }
    return;
  }
  if (g_downPart == Part::Tile) {
    if (row >= 0) openCard(row);
    return;
  }
  if (away()) return;
  if (panel::onNotes(x, y)) return open(Page::Alerts);
  if (snap().usageCount && panel::onGauges(x, y)) openUsage();
}

void tapped(float x, float y) {
  if (g.page != Page::Main) {
    if (g_slideTo <= 0 || g.page != g_downPage) return;  // closed, or another one, under the finger
    const uint32_t least = g.page == Page::Ask ? kAskNewMs : kNewMs;
    if (g.page != Page::Talk && static_cast<int32_t>(g_fingerAt - g_enteredAt) < static_cast<int32_t>(least)) return;
  } else if (g_downPage != Page::Main && !g_leaving) {
    return;
  }
  switch (g.page) {
    case Page::Main: tappedMain(x, y); return;
    case Page::Ring:
      if (!panel::pageCaught()) close();
      return;
    case Page::Alerts: {
      if (panel::pageCaught()) return;
      if (!g_downAlert.id) return close();
      // cards that have just moved were not what the finger was for
      if (static_cast<int32_t>(g_fingerAt - panel::alertsMovedAt()) < static_cast<int32_t>(kNewMs)) return;
      kit::Alert all[kit::kAlertMost];
      const int n = kit::alerts(snap(), cards(), all);
      for (int i = 0; i < n; i++) {
        if (all[i].kind != g_downAlert.kind || all[i].id != g_downAlert.id) continue;
        openAlert(all[i]);
        return;
      }
      return;
    }
    case Page::Usage: close(); return;
    case Page::Card:
      if (!cardNewest(x, y)) close();
      return;
    case Page::Settings:
      if (!settingsTap(x, y, g_hooks)) close();
      return;
    case Page::Ask:
      if (askTap(x, y)) close();
      return;
    case Page::Permit:
      if (g.ms - g_downAt < kPressMs) answerTap(x, y, g_fingerAt);
      return;
    case Page::Question: answerTap(x, y, g_fingerAt); return;
    case Page::Talk:
      if (panel::rowMenuTap(x, y, g_fingerAt)) close();
      return;
    default: close(); return;
  }
}

void touches() {
  const ui::Touch& t = ui::touch();
  if (g.page == Page::Face && t.count != g_touches) return faceGone();
  if (t.count != g_touches) {
    g_touches = t.count;
    g_down = true;
    g_strayed = false;
    g_leaving = g.page != Page::Main && g_slideTo <= 0;
    g_openAt = g.open;
    g_drag = Drag::None;
    g_downAt = g.ms;
    g_fingerAt = t.at;
    glass::flatOf(t.x0, t.y0, g_x0, g_y0);
    g_x = g_x0;
    g_y = g_y0;
    // a finger off the grown gauges is for the main screen, which is all there
    if (g.page == Page::Usage && !panel::onGauges(g_x0, g_y0)) gone();
    g_caught = g_thrown && g.page == Page::Main;
    g_thrown = false;
    g_hasAllow = g.page == Page::Permit && answerAllowAt(g_x0, g_y0, g_fingerAt);
    choiceUp();  // a lift not seen
    if (g.page == Page::Card && !g_leaving) cardChoiceDown(g_x0, g_y0, g_fingerAt);
    if (g.page == Page::Settings && !g_leaving) settingsDown(g_x0, g_y0);
    if ((g.page == Page::Alerts || g.page == Page::Ring) && !g_leaving) panel::pageDown();
    aim(g_x0, g_y0);
    g_middle = g.page == Page::Main && !g_caught && g_downPart == Part::None && !panel::swipeOpen() &&
               hypotf(g_x0 - kC, g_y0 - kC) < 110;
  }
  if (!g_down) return;
  if (ui::dark()) {  // PWR was pressed with a finger on the glass
    letGo();
    return;
  }
  glass::flatOf(t.x, t.y, g_x, g_y);
  float dx = g_x - g_x0, dy = g_y - g_y0;
  const float way = hypotf(t.x - t.x0, t.y - t.y0);
  const float wide = max(fabsf(dx), fabsf(dy)), narrow = min(fabsf(dx), fabsf(dy));
  if (g_drag == Drag::None && way >= (wide >= 1.6f * narrow ? kSlop : kPlain)) {
    g_strayed = true;
    g_middle = g_hasAllow = false;
    choiceCancel();
    settingsLet();
    if (g_leaving && g.page != Page::Main) gone();  // the swipe is for the main screen
    judge(dx, dy);
    if (g_drag == Drag::Dead && way < kSure) g_drag = Drag::None;  // a finger often sets off askew
    if (g_drag == Drag::Roll || g_drag == Drag::Scroll) {  // or it would jump by the slop
      const float slop = copysignf(min(fabsf(dy), kSlop), dy);
      g_y0 += slop, dy -= slop;
    } else if (g_drag == Drag::Swipe) {
      const float slop = copysignf(min(fabsf(dx), kSlop), dx);
      g_x0 += slop, dx -= slop;
    }
  }
  if (g_slideTo <= 0) g_hasAllow = false;  // BOOT closed the page under the finger
  if (t.down) {
    const uint32_t held = g.ms - g_downAt;
    g.held = g_hasAllow ? min(1.0f, held / static_cast<float>(kHoldMs)) : 0;
    if (g_drag == Drag::None && held >= kHoldMs && (g_middle || g_hasAllow)) {
      g_down = false;
      g.held = 0;
      if (g_hasAllow) {
        answerAllow(g_fingerAt);  // the page stays, and says what became of it
      } else {
        settingsOpen();
        open(Page::Settings);
      }
      return;
    }
    if (g.page == Page::Settings && !g_strayed && g_slideTo > 0 && settingsHeld(held, g_hooks)) {
      g_down = false;
      return;
    }
    if (t.two) choiceCancel();  // a second finger came
    if (g.page == Page::Card && g_drag == Drag::None && g_slideTo > 0) choiceHold(held);
    moved(dx, dy);
    return;
  }
  g_down = false;
  g.held = 0;
#if CHATQ_DEV
  trace::note("gesture page %d open %.2f, from %.0f,%.0f by %.0f,%.0f in %lu ms: %s %d", static_cast<int>(g.page), g.open,
              g_x0, g_y0, dx, dy, static_cast<unsigned long>(g.ms - g_downAt),
              g_drag != Drag::None ? "drag" : g_strayed ? "nothing" : "tap", static_cast<int>(g_drag));
#endif
  const bool choice = choiceUp();  // a tap on its bubble is its own, held or not
  if (g_drag == Drag::None) {
    // on a page mostly gone when the finger came, it is for what is under it
    if (!g_strayed && g_leaving && g_openAt < 0.5f && g.page != Page::Main) gone();
    if (!g_strayed && !g_caught && !(choice && g.page == Page::Card)) tapped(g_x0, g_y0);
    settingsLet();
    return;
  }
  moved(dx, dy);  // its last way may not have been seen: a page was being drawn
  lifted(dx, dy);
}

// With no finger on them: a thrown list runs on, and what was pulled past an end
// comes back. `since` is the last pass's length.
void coast(uint32_t since, float eased) {
  if (g_down) {
    g_grownAt = g.ms;
    return;
  }
  if (g_thrown) {
    const float in = listIn(g_throwTo);  // the list may have shrunk
    const float way = in - g.list;
    float step = way * (1 - powf(0.8f, min<uint32_t>(since, 100) / 33.0f));
    if (fabsf(step) < 1) step = copysignf(1, way);  // or a short pass would round to where it stands
    g_thrown = g.anim && fabsf(way) > 1;
    panel::listTo(g_thrown ? g.list + step : in);
  } else if (const float in = listIn(g.list); g.list != in) {
    const float to = g.list + (in - g.list) * eased;
    panel::listTo(!g.anim || fabsf(in - to) < 0.5f ? in : to);
  }
  if (g.page == Page::Usage) {
    g.usageAt = min(g.usageAt, max(0, snap().usageCount - 1));
    if (!snap().usageCount || g.ms - g_grownAt >= kGrownMs) return close();
    g.usage += (g.usageAt - g.usage) * eased;
    if (!g.anim || fabsf(g.usageAt - g.usage) < 0.01f) g.usage = g.usageAt;
  }
}

// the ring round "Allow once" as it is held
void ringTick() {
  static int was = 0;
  const int now = lroundf(g.held * 24);
  if (now == was) return;
  was = now;
  answerHeld();
}

// ---- the dark over the picture, row by row

float g_dark = 0;  // the page's share

// Every page but the face has its own ground; the face is thin lines on black.
uint8_t darkAt(int) { return g.page == Page::Face ? lroundf(g_dark * 32) : 0; }

void newSnap() {
  mainSnap();
  if (g.m.linked != g_linked) {
    g_thrown = false;
    panel::swipeShut();
    panel::listTo(0);
  }
  g_linked = g.m.linked;
  if (!g.m.linked) answerForget();
  // the settings stay: the WiFi is put right there
  if (!g.m.linked && g.page != Page::Settings && g.page != Page::Face) close();
}

}  // namespace

// a question's box is headed by what it asks, where Character view's has its name
const char* talkVoice() { return askNowKind() == kit::AlertKind::Ask ? "CONTINUE?" : "RELOAD?"; }

bool build(const Hooks& hooks) {
  g_hooks = hooks;
  g.anim = store::anim();
  g.bright = store::bright();
  g_none = static_cast<cqlink::Snapshot*>(cqlink::psAlloc(sizeof(cqlink::Snapshot)));
  memset(g_none, 0, sizeof(*g_none));
  g.m.snap = g_none;
  g_noCards = static_cast<cqlink::Cards*>(cqlink::psAlloc(sizeof(cqlink::Cards)));
  memset(g_noCards, 0, sizeof(*g_noCards));
  g.m.cards = g_noCards;
  lv_obj_t* holder = kit::screen();  // never shown: glass draws the picture
  g_ready = cardBegin() && answerBegin() && glass::begin(skin::player::build(holder));
  if (g_ready) glass::painter(glass::Base, drawMain);
  return g_ready;
}

void show(bool shown) {
  if (!g_ready || shown == g_shown) return;
  g_shown = shown;
  if (!shown) {
    letGo();
    if (g.page == Page::Face) faceGone();
    if (g.page == Page::Talk) gone();
    glass::leave();
    return;
  }
  g_down = false;
  g_touches = ui::touch().count;  // one already down is not for this
  glass::take();
}

// `foot`, a refusal or "", stands over the foot of the main screen
void tick(const kit::Model& m, const cqlink::tcp::View& v, const char* foot) {
  if (!g_ready || !g_shown) return;
  g.m = m;
  g.v = &v;
#if CHATQ_DEV
  g_slowest = max<uint32_t>(g_slowest, millis() - g.ms);
#endif
  const uint32_t before = g.ms;
  g.ms = millis();
  // the share of what is left that is gone in this pass: a page's passes are long
  const float eased = 1 - powf(0.7f, min<uint32_t>(g.ms - before, 300) / 33.0f);
#if CHATQ_DEV
  if (g_demo) {
    g.m.linked = true;
    g.m.snap = g_demo;
    g.m.seq = 1;
    g.m.cards = g_demoCards;
    g.m.timed = true;
    if (!g.m.utcMs) g.m.utcMs = 1766480000000LL + g.ms;
    g.m.haveTime = true;
    if (g_demoAir >= 0) {
      g.m.linked = false;
      g.m.snap = g_none;
      g.m.cards = g_noCards;
    }
    static cqlink::tcp::View arriving;
    if (g_demoSkin) {
      arriving = v;
      const int pct = (g.ms - g_demoSkin) / 80;
      arriving.receiving = pct > 100 ? -1 : pct;
      g.v = &arriving;
      if (pct > 100) g_demoSkin = 0, g_demoLanded++;
    }
  }
#endif
  if (g.m.seq != g_seq || g.m.linked != g_linked) {
    g_seq = g.m.seq;
    newSnap();
  }

  trace::mark("hud");
  touches();
  trace::mark("touch");

  if (g.open != g_slideTo) {
    const float k = static_cast<int32_t>(g.ms - g_slideAt) / static_cast<float>(kSlideMs);
    g.open = k >= 1 ? g_slideTo : pen::mix(g_slideFrom, g_slideTo, pen::ease(k));
  }
  if (g.page != Page::Main && g.open <= 0 && g_slideTo <= 0 && !g_down) gone();
  coast(g.ms - before, eased);
  if (g_chargeAt && g.ms - g_chargeAt >= kChargeMs) {
    g_chargeAt = 0;
    if (g_rest) faceOpen(false);
    else if (g.page == Page::Face) close();
  }

  tickPage();
  say(foot);
  mainTick();
  uint32_t landed = skin::store::generation();
  wlan::State air = wlan::state();
#if CHATQ_DEV
  landed += g_demoLanded;
  if (g_demo && g_demoAir >= 0) air = static_cast<wlan::State>(g_demoAir);
#endif
  transferTick(landed, air);
  if (g.page == Page::Permit) ringTick();

  // the grown gauges stand on the main screen itself
  glass::reveal(g_side, g.page == Page::Usage ? 0 : g.open);
  g_dark = g.open;
  glass::dim(darkAt);
  if (g.page == Page::Face && g.open >= 1) glass::still();  // the picture is not seen, nor drawn
  glass::tick("idle");  // no character, no moods
}

int bright() { return g.bright; }

void home() {
  close();
  if (g_ready && panel::swipeOpen()) panel::swipeShut();
}

void rest(bool on) {
#if CHATQ_DEV
  if (g_demoFace) return;
#endif
  if (!g_ready || !g_shown || on == g_rest) return;
  if (!on) return faceGone();
  g_rest = true;
  if (g_chargeAt) return;  // it tells of a cable yet, and the face comes after
  g_down = false;
  faceOpen(false);
  openNow(Page::Face);
}

bool resting() { return g_rest; }

bool charge() {
  if (!g_ready || !g_shown || ui::touching() || (g.page != Page::Main && g.page != Page::Face)) return false;
  g.ms = millis();
  g_chargeAt = g.ms | 1;
  faceOpen(true);
  if (g.page != Page::Face || g_slideTo <= 0) openNow(Page::Face);
  return true;
}

bool charging() { return g_chargeAt; }

// Its row says so by itself, as the PC's does. The others are Character view's banners.
bool finished() {
  static cqlink::Ev ev;
  bool any = false;
  while (cqlink::tcp::takeEv(ev)) any = any || !strcmp(ev.kind, "finished");
  return any;
}

bool back() {
  if (g.page == Page::Face) {
    faceGone();
    return true;
  }
  if (g.page == Page::Question && g_slideTo > 0 && answerBack()) return true;
  if (g.page != Page::Main) {
    close();
    return true;
  }
  if (g_ready && panel::swipeOpen()) {
    panel::swipeShut();
    return true;
  }
  return false;
}

void openAsk(kit::AlertKind kind, uint32_t id) {
  panel::swipeShut();  // its bin is not left live under this
  if (kind == kit::AlertKind::Question) {  // its chat's card, where the list has one
    if (const int row = choiceRow(id); row >= 0) {
      g.ms = millis();
      return openCard(row);
    }
  }
  if (kind == kit::AlertKind::Permit || kind == kit::AlertKind::Question) {
    g.ms = millis();
    answerOpen(kind, id);
    open(kind == kit::AlertKind::Permit ? Page::Permit : Page::Question);
    return;
  }
  askOpen(kind, id);
  open(Page::Ask);
}

bool asking() { return (g.page == Page::Ask || answering() || cardAsks()) && g_slideTo > 0; }
uint32_t askId() { return cardAsks() ? cardAsks() : answering() ? answerId() : askNow(); }
kit::AlertKind askKind() {
  return cardAsks() ? kit::AlertKind::Question : answering() ? answerKind() : askNowKind();
}
// a tile left pulled counts, so that it shuts by itself as a page does
bool busy() { return g.page != Page::Main || g_down || panel::swipeOpen(); }
// there is no question menu; a pulled tile is what an ask may open over
bool talking() { return g.page == Page::Main && !g_down && panel::swipeOpen(); }

#if CHATQ_DEV
int demoWhen = -1;
bool demoing() { return g_demo != nullptr; }

namespace {

// the permit's and the question's sample cards, reworded as the mock's
void demoAsks(int64_t now) {
  answerDemo(*g_demoCards, now);
  cqlink::PermitCard& p = g_demoCards->permit[0];
  strlcpy(p.what, "npm test", sizeof(p.what));
  strlcpy(p.about, "run the unit tests", sizeof(p.about));
  strlcpy(p.chat, "Fix the login redirect", sizeof(p.chat));
  p.part = false;
  cqlink::AskCard& a = g_demoCards->ask[0];
  strlcpy(a.chat, "Fix the login redirect", sizeof(a.chat));
  a.count = 1;
  strlcpy(a.q[0].o[a.q[0].optionCount++].label, "a new branch", sizeof(a.q[0].o[0].label));
  g_demoCards->askCount = 0;  // the mock's alerts have no question: step 14 brings it
}

// The agreed mock's chats, usage and notes, so that the pages can be held against it.
// Chats: its G and MORE, the clock in minutes (down: it counts down, as "-0h48"), the
// mark "" being its ring. Usage: Claude 62 and week 38 with 108 of 300 minutes left
// (the line .64), Codex 24 and 51 with 190 left (.367), read a minute ago. Notes: its
// five; the permit's and the question's cards are hud_answer.cpp's samples, reworded.
void demoBuild() {
  g_demo = static_cast<cqlink::Snapshot*>(cqlink::psAlloc(sizeof(cqlink::Snapshot)));
  memset(g_demo, 0, sizeof(*g_demo));
  cqlink::Snapshot& s = *g_demo;
  const int64_t now = g.m.utcMs ? g.m.utcMs : 1766480000000LL + millis();
  g.m.utcMs = now;
  static const struct {
    const char *project, *status, *sign, *mark, *title;
    int min;
    bool down, unread;
  } kChats[] = {
      {"Webshop", "waiting", "need", "panel", "Fix the checkout rounding bug", 3, false, true},
      {"Webshop", "busy", "work", "panel", "Add the order export", 12, false, false},
      {"Website", "cutoff", "cut", "", "Fix the login redirect", 48, true, false},
      {"Parser", "busy", "work", "term", "Port the card", 41, false, false},
      {"Parser", "idle", "done", "panel", "Fix the build", 95, false, false},
      {"Docs", "queued", "queue", "term", "Tidy the release notes", 18, false, false},
      {"Docs", "idle", "done", "panel", "Rename the settings keys", 125, false, false},
      {"Viewer", "running", "work", "panel", "Export the weekly report", 7, false, false},
      {"Viewer", "idle", "done", "term", "Name the new skins", 252, false, false}};
  for (const auto& c : kChats) {
    cqlink::Row& r = s.rows[s.rowCount++];
    snprintf(r.key, sizeof(r.key), "demo-%d", s.rowCount);
    strlcpy(r.kind, *c.mark ? "session" : "cutoff", sizeof(r.kind));  // mark() rings what is no session
    strlcpy(r.status, c.status, sizeof(r.status));
    strlcpy(r.sign, c.sign, sizeof(r.sign));
    strlcpy(r.mark, c.mark, sizeof(r.mark));
    strlcpy(r.project, c.project, sizeof(r.project));
    strlcpy(r.title, c.title, sizeof(r.title));
    (c.down ? r.clockTo : r.clockFrom) = now + (c.down ? 1 : -1) * c.min * 60000LL;
    r.since = now - c.min * 60000LL;
    r.unread = c.unread;
    const bool inUse = !strcmp(c.status, "busy") || !strcmp(c.status, "waiting") || !strcmp(c.status, "running");
    r.acts = cqlink::kActOpen | cqlink::kActArchive | (c.unread ? cqlink::kActRead : cqlink::kActUnread) |
             (inUse ? 0 : cqlink::kActDelete);
  }
  cqlink::groupRows(s);
  s.counts.waiting = s.counts.running = s.counts.queued = s.counts.cutOff = s.counts.unread = 1;
  s.counts.busy = 2;
  s.counts.idle = 3;

  static const struct {
    const char* name;
    int five, week, left;
  } kUse[] = {{"claude", 62, 38, 108}, {"codex", 24, 51, 190}};
  for (const auto& u : kUse) {
    cqlink::Usage& o = s.usage[s.usageCount++];
    strlcpy(o.provider, u.name, sizeof(o.provider));
    o.windowCount = 2;
    strlcpy(o.windows[0].label, "5h", sizeof(o.windows[0].label));
    strlcpy(o.windows[1].label, "week", sizeof(o.windows[1].label));
    o.windows[0].pct = u.five;
    o.windows[1].pct = u.week;
    o.windows[0].reset = o.expReset = now + u.left * 60000LL;
    o.expLen = 300 * 60000LL;
    o.asof = now - 60000LL;
  }

  s.hasAsk = true;
  s.ask.id = kit::idOf("demo-ask");
  s.ask.count = s.ask.titleCount = 2;
  strlcpy(s.ask.titles[0], "Fix the build", sizeof(s.ask.titles[0]));
  strlcpy(s.ask.titles[1], "Port the card", sizeof(s.ask.titles[1]));
  strlcpy(s.ask.say, "the limit was over at 13:00 \xC2\xB7 2 can continue", sizeof(s.ask.say));

  s.reloadCount = 1;
  strlcpy(s.reloads[0].key, "1:demo", sizeof(s.reloads[0].key));
  strlcpy(s.reloads[0].window, "Webshop", sizeof(s.reloads[0].window));
  s.reloads[0].seen = now;
  strlcpy(s.reloads[0].text, "Webshop needs a reload", sizeof(s.reloads[0].text));

  static const char* const kNote[][3] = {{"MEMORY", "memory 14.2 GB", "dim"}, {"ERROR", "usage: no answer", "error"}};
  for (const auto& t : kNote) {
    cqlink::Note& o = s.notes[s.noteCount++];
    strlcpy(o.word, t[0], sizeof(o.word));
    strlcpy(o.text, t[1], sizeof(o.text));
    strlcpy(o.tone, t[2], sizeof(o.tone));
    o.lit = 100;
    o.red = !strcmp(o.tone, "error");
  }
  strlcpy(s.mood, "idle", sizeof(s.mood));
  cardDemo();

  g_demoCards = static_cast<cqlink::Cards*>(cqlink::psAlloc(sizeof(cqlink::Cards)));
  demoAsks(now);
}

}  // namespace

// The steps keep hud.cpp's numbers; those of what Panel view has not are gone.
// 39 is Panel view's own: claude's 5h running out, a third gauge of three windows
// and a queued chat that can be told not to continue.
void demo(int step) {
  if (!g_ready) return;
  if (!g_demo) {
    demoBuild();
    return;
  }
  g_demoAir = -1;
  kit::Alert all[kit::kAlertMost];
  switch (step) {
    case 4:  // a chat at work has finished
      strlcpy(g_demo->rows[3].status, "idle", sizeof(g_demo->rows[3].status));
      strlcpy(g_demo->rows[3].sign, "unread", sizeof(g_demo->rows[3].sign));
      g_demo->rows[3].unread = true;
      g_seq = 0;
      break;
    case 5:  // its reset is a moment off
      g_demo->usage[1].expReset = g.m.utcMs + 500;
      g_seq = 0;
      break;
    case 7:
      g_demo->reloads[0].seen = g.m.utcMs;
      [[fallthrough]];
    case 13:    // the permit
    case 14: {  // the questions
      if (*g_demoCards->ask[0].key) demoAsks(g.m.utcMs);  // a card step's sample is there
      const kit::AlertKind want = step == 13   ? kit::AlertKind::Permit
                                  : step == 14 ? kit::AlertKind::Question
                                               : kit::AlertKind::Reload;
      if (step == 14) g_demoCards->askCount = 1, g_seq = 0;
      const int n = kit::alerts(*g_demo, *g_demoCards, all);
      for (int i = 0; i < n; i++) {
        if (all[i].kind != want) continue;
        answerForget();  // a sample can be answered again
        openAsk(all[i].kind, all[i].id);
        break;
      }
      break;
    }
    case 23: charge(); break;
    case 24:  // the clock at rest; a touch ends it
      g_rest = g_demoFace = true;
      faceOpen(false);
      openNow(Page::Face);
      break;
    case 26: hw::fakeCable = 0; break;  // the cable out, in and charging, and as it is
    case 27: hw::fakeCable = 1; break;
    case 28: hw::fakeCable = -1; break;
    case 29: ui::setDark(!ui::dark()); break;  // PWR
    case 30: break;  // only what is told below
    case 31: demoWhen = store::kNever; break;  // Always on, whatever is set
    case 32: demoWhen = store::kPlugged; break;
    case 33: demoWhen = store::kAlways; break;
    case 9:
      settingsOpen();
      open(Page::Settings);
      break;
    case 11: g_demoSkin = g_demoSkin ? 0 : millis() | 1; break;
    case 12:  // the open card's chat archived: its row goes
      if (const cqlink::Row* row = g.page == Page::Card ? cardRow() : nullptr) {
        const int i = row - g_demo->rows;
        memmove(&g_demo->rows[i], &g_demo->rows[i + 1], (--g_demo->rowCount - i) * sizeof(cqlink::Row));
      }
      g_seq = 0;
      break;
    case 19: g_demoAir = static_cast<int>(wlan::State::Connecting); break;
    case 20: g_demoAir = static_cast<int>(wlan::State::Joined); break;
    case 21: g_demoAir = static_cast<int>(wlan::State::WrongPassword); break;
    case 22:  // as many chats as there can be
      while (g_demo->rowCount < cqlink::kRows) {
        const int i = g_demo->rowCount++;
        g_demo->rows[i] = g_demo->rows[i - 9];
        snprintf(g_demo->rows[i].key, sizeof(g_demo->rows[i].key), "demo-%d", i + 1);
      }
      cqlink::groupRows(*g_demo);
      g_seq = 0;
      break;
    case 39: {
      const int64_t now = g.m.utcMs;
      cqlink::Usage& cl = g_demo->usage[0];
      cl.windows[0].pct = 60;
      cl.windows[0].reset = cl.expReset = now + 180 * 60000LL;  // on to 150 %: out in 80 minutes
      cl.windows[1].reset = now + 3 * 86400000LL;
      cl.asof = now;
      cqlink::Usage& cp = g_demo->usage[2];
      g_demo->usageCount = 3;
      strlcpy(cp.provider, "copilot", sizeof(cp.provider));
      cp.asof = now - 60000LL;
      static const struct {
        const char* label;
        int pct;
      } kQuota[] = {{"premium", 100}, {"chat", 10}, {"code", 75}};  // of no known length: no pace
      cp.windowCount = 3;
      for (int i = 0; i < 3; i++) {
        strlcpy(cp.windows[i].label, kQuota[i].label, sizeof(cp.windows[i].label));
        cp.windows[i].pct = kQuota[i].pct;
        cp.windows[i].limited = !i;  // its reset is the one said
        cp.windows[i].reset = now + 6 * 86400000LL;
      }
      for (int i = 0; i < g_demo->rowCount; i++) {
        if (!strcmp(g_demo->rows[i].status, "queued")) g_demo->rows[i].acts |= cqlink::kActDont;
      }
      g_seq = 0;
      break;
    }
    case 40:  // a question in its chat's card: at rest, picked, held, sending
    case 41:
    case 42:
    case 43:
    case 44:  // shown only
    case 45:  // four questions of four long choices, at their top
    case 46:  // and scrolled, the hint pinned
    case 47:  // answered, the chat going on
      strlcpy(g_demo->rows[0].title, "Fix the login redirect", sizeof(g_demo->rows[0].title));
      strlcpy(g_demo->rows[0].project, "webshop", sizeof(g_demo->rows[0].project));
      panel::swipeShut();
      gone();
      cardOpen(0);
      open(Page::Card);
      cardAskDemo(step, *g_demoCards);
      break;
    case 48:
      alertsDemo(*g_demo, *g_demoCards);
      g_seq = 0;
      break;
    case 49:  // as many providers as there can be
      while (g_demo->usageCount < cqlink::kProviders) {
        static const char* const kMore[] = {"antigravity", "gemini", "cursor", "other"};
        cqlink::Usage& o = g_demo->usage[g_demo->usageCount];
        o = g_demo->usage[0];
        strlcpy(o.provider, kMore[g_demo->usageCount % 4], sizeof(o.provider));
        o.windows[0].pct = 6 + 9 * g_demo->usageCount;
        o.old = ++g_demo->usageCount == cqlink::kProviders;
      }
      g_seq = 0;
      break;
    case 50:  // the theme: the PC's own again, dark, light, high contrast
    case 51:
    case 52:
    case 53: panel::sampleLook(step - 50); break;
    default: break;
  }
  Serial.printf("demo: page %d%s, open %.2f, slowest pass %lu ms, screen %s%s%s\n", static_cast<int>(g.page),
                g.page == Page::Face ? " (face)" : "", g.open, static_cast<unsigned long>(g_slowest),
                ui::dark() ? "dark" : "lit", g_rest ? ", resting" : "", g_chargeAt ? ", charging" : "");
  g_slowest = 0;
  const glass::Cost c = glass::cost();
  const uint32_t n = max<uint32_t>(c.frames, 1);
  Serial.printf("demo: %lu frames, worst %lu ms, each: draw %lu us, bend %lu us, send %lu us\n",
                static_cast<unsigned long>(c.frames), static_cast<unsigned long>(c.worstMs),
                static_cast<unsigned long>(c.drawUs / n), static_cast<unsigned long>(c.bendUs / n),
                static_cast<unsigned long>(c.sendUs / n));
}
#endif

}  // namespace hud
