#include "hud.h"

#include <math.h>

#include "../link/mem.h"
#include "../m0/hw.h"
#include "../m0/ui.h"
#include "../skin/player.h"
#include "../skin/store.h"
#include "../sys/nvs.h"
#include "../sys/trace.h"
#include "hud_in.h"

namespace hud {

State g{};

namespace {

using pen::Key;

constexpr float kSlop = 24;           // less than this on the glass, 2.3 mm, is a tap: a finger that presses rolls
constexpr float kSure = 48;           // a way that means nothing is asked again until here
constexpr float kPlain = 32;          // one that is neither along nor across is a tap until here
constexpr uint32_t kNewMs = 120;      // a page as new as this was not what the finger was for
constexpr uint32_t kAskNewMs = 600;   // nor a question, whose rows act at once
constexpr uint32_t kPressMs = 600;    // longer is no tap on a permit's Deny: it is a hold, meant for the row above
constexpr uint32_t kHoldMs = 800;
constexpr uint32_t kSlideMs = 320;
constexpr uint32_t kSadMs = 10000;    // a chat that has just begun to wait
constexpr uint32_t kLevelPageMs = 8000;
constexpr float kSwipe = 60;          // a pull this long closes a page that does not follow it
constexpr float kPull = 190, kPullDown = 150;  // a page all the way open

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
uint32_t g_closeAt = 0;  // 0: it stays until closed
bool g_keyCloses = false;  // the card goes once its pressed key has blinked, as the PC's does

float g_rollTo = 0;

constexpr uint32_t kChargeMs = 3000;
bool g_rest = false;       // the clock face stands there for a dark screen
uint32_t g_chargeAt = 0;   // 0: it does not tell of a cable

// the finger
enum class Drag : uint8_t { None, Open, Roll, Scroll, Along, Usage, Close, Away, Dead };
uint32_t g_touches = 0;
bool g_down = false, g_strayed = false;  // strayed: it went somewhere, so no tap
bool g_leaving = false;  // it came down on a page that was closing
float g_openAt = 0;      // how much of the page was there then
Drag g_drag = Drag::None;
float g_x0 = 0, g_y0 = 0, g_x = 0, g_y = 0;
float g_hold = 0;  // the roll or the gauges when it began
uint32_t g_downAt = 0;   // when this saw it come, which a hold counts from
uint32_t g_fingerAt = 0;  // when it came: earlier, if a page was being drawn
Page g_downPage = Page::Main;
char g_downKey[cqlink::kKeySize] = "";  // the chat under it then: a list may move before it lifts
kit::Alert g_downAlert{};
uint32_t g_enteredAt = 0;  // when the page came up
bool g_hasKey = false, g_middle = false, g_hasAllow = false;

int32_t g_waiting = -1;
uint32_t g_waitAt = 0;

#if CHATQ_DEV
cqlink::Snapshot* g_demo = nullptr;
cqlink::Cards* g_demoCards = nullptr;
uint32_t g_demoSkin = 0;  // when a sample of one began to arrive
uint32_t g_demoLanded = 0;
int g_demoAir = -1;  // no PC, and the WiFi in this state
bool g_demoEv = false;
bool g_demoFace = false;  // the clock face, whatever screens.cpp says
uint32_t g_slowest = 0;  // from one tick to the next
#endif

glass::Draw drawOf(Page p) {
  switch (p) {
    case Page::Titles: return drawTitles;
    case Page::Alerts: return drawAlerts;
    case Page::Usage: return drawUsage;
    case Page::Card: return drawCard;
    case Page::Settings: return drawSettings;
    case Page::Ask: return drawAsk;
    case Page::Wait: return drawWait;
    case Page::Permit:
    case Page::Question: return drawAnswer;
    case Page::Talk: return drawTalk;
    case Page::Face: return drawFace;
    default: return nullptr;
  }
}

glass::From sideOf(Page p) {
  switch (p) {
    case Page::Usage:
    case Page::Wait: return glass::From::Ten;
    case Page::Alerts: return glass::From::Top;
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
  if (g.page == Page::Talk) return gone();  // it goes as it came: at once
  if (g.page != Page::Main && g_slideTo != 0) slide(0);  // asked for at every pass, it goes once
}

// What has changed on the page is to be drawn again; what it was for is gone: closed.
void tickPage() {
  bool there = true;
  switch (g.page) {
    case Page::Titles: mainTick(); break;
    case Page::Usage: usageTick(); break;
    case Page::Card: there = cardTick(); break;
    case Page::Settings: settingsTick(); break;
    case Page::Ask: there = askTick(); break;
    case Page::Wait: there = waitTick(); break;
    case Page::Permit:
    case Page::Question: there = answerTick(); break;
    case Page::Talk: there = menuTick(); break;
    case Page::Face: faceTick(); break;
    default: break;
  }
  if (!there) close();
}

bool nextEv(cqlink::Ev& ev) {
#if CHATQ_DEV
  if (g_demoEv) {
    g_demoEv = false;
    strlcpy(ev.kind, "failed", sizeof(ev.kind));
    strlcpy(ev.title, "Archived from its card", sizeof(ev.title));
    return true;
  }
#endif
  return cqlink::tcp::takeEv(ev);
}

// Puts a page over the main screen, or in place of the one that is there.
void enter(Page p) {
  bannerStop();
  sayStop();
  if (p != Page::Talk) {
    if (g.page == Page::Talk) gone();  // so that `p` comes from its side
    talkCover();
  }
  if (g.page == Page::Card && p != Page::Card) cardClose();
  if (g.page == Page::Main) {
    g.open = 0;
    g_side = sideOf(p);
  }
  g.page = p;
  g.held = 0;
  g_closeAt = 0;
  g_keyCloses = false;
  g_enteredAt = millis();
  if (p == Page::Titles) listOpen();
  if (p == Page::Alerts) g.alerts = 0;
  glass::painter(glass::Over, drawOf(p));
  tickPage();  // now, or it would find all of it changed after it is drawn
}

// What `p` shows is set before this.
void open(Page p) {
  enter(p);
  slide(1);
  g_slideAt = g_enteredAt = millis();
}

void gone() {
  if (g.page == Page::Card) cardClose();
  if (g.page == Page::Talk) menuLeft();
  g.page = Page::Main;
  g.open = g_slideFrom = g_slideTo = 0;  // the menu goes with no slide
  g.held = 0;
  g_closeAt = 0;
  g_keyCloses = false;
}

// at once, with no slide
void openNow(Page p) {
  enter(p);
  g_side = glass::From::Right;
  g.open = g_slideFrom = g_slideTo = 1;
}
void openTalk() { openNow(Page::Talk); }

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

void openUsage(int provider) {
  g.usageAt = 0;
  for (int i = 0; i < snap().usageCount; i++) {
    if (usageOrder(i) == provider) g.usageAt = i;
  }
  g.usage = g.usageAt;
  open(Page::Usage);
}

void openCard(int row) {
  cardOpen(row);
  open(Page::Card);
}

bool answering() { return g.page == Page::Permit || g.page == Page::Question; }

void openAlert(const kit::Alert& a) {
  switch (a.kind) {
    case kit::AlertKind::Note:
      close();
      say(snap().notes[a.index].text);
      break;
    default: openAsk(a.kind, a.id); break;
  }
}

// the chat at the rim at this height, or -1
int chatNear(float y) {
  if (!chats()) return -1;
  const float e = (y - kC) / kPitch;
  if (chatSeen(e) < 0.5f) return -1;
  const int n = lroundf(g.roll + e);
  return isChat(n) ? n : -1;
}

// ---- the finger

// how far a way goes along the gauges' own, in from the rim
float inward(float dx, float dy) { return dx * 0.857f + dy * 0.515f; }

bool g_past = false;  // the drag has gone past the first or the last gauge
bool g_across;  // a drag on the usage page counts from side to side, else up and down

void judge(float dx, float dy) {
  const float ax = fabsf(dx), ay = fabsf(dy);
  // the usage is pulled in from its gauge at 10 o'clock and from nowhere else:
  // a pull right from the left is what goes back
  // the gauge itself takes any way in; about it one that is mostly down is for the alerts
  const bool on = g_x0 < 125 && g_y0 >= 60;
  const bool gauge = g_x0 < 170 && g_y0 < 290 && snap().usageCount && inward(dx, dy) > 0 && (on || dy < 1.7f * dx);
  switch (g.page) {
    case Page::Main:
      if (g_x0 > 300 && ay > ax && rolls() && g_y0 > 100) {
        g_drag = Drag::Roll;
        g_hold = g.roll;
        return;
      }
      if (g_y0 < 150 && dy > ax && !gauge) enter(Page::Alerts);
      else if (g_x0 > kC && -dx > ay && chats()) enter(Page::Titles);
      else if (gauge) {
        g.usageAt = 0;
        g.usage = 0;
        enter(Page::Usage);
      } else if (g_y0 > 300 && -dy > ax) {  // on the right the chats have it, above
        settingsOpen();
        enter(Page::Settings);
      } else {
        g_drag = Drag::Dead;
        return;
      }
      g_drag = Drag::Open;
      return;
    case Page::Titles:
      if (ay > ax) {
        g_drag = listRolls() ? Drag::Roll : Drag::Dead;
        g_hold = g.list;
      } else {
        g_drag = dx > 0 ? Drag::Close : Drag::Dead;
      }
      return;
    case Page::Alerts: {
      // up reads on; from the foot, or with no more to come, it pushes the page away
      const float at = alertsIn(g.alerts);  // it may still be easing back to its end
      if (ay > ax && g_y0 < 430 && alertsIn(at + (dy < 0 ? 1 : -1)) != at) {
        g_drag = Drag::Roll;
        g_hold = g.alerts;
      } else {
        g_drag = -dy > ax ? Drag::Close : dx > ay ? Drag::Away : Drag::Dead;
      }
      return;
    }
    case Page::Usage:
      g_drag = Drag::Usage;
      g_hold = g.usage;
      g_across = ax >= ay;
      g_past = false;
      return;
    case Page::Card:
      if (g_x0 > 380 && ay > ax) g_drag = Drag::Along;
      else if (ay > ax) g_drag = Drag::Scroll;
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
    case Page::Ask:
    case Page::Wait: g_drag = Drag::Away; return;
    case Page::Permit:
    case Page::Question:  // up and down over the text reads it; anything else leaves
      g_drag = ay > ax && answerScrolls(g_y0) ? Drag::Scroll : Drag::Away;
      answerHold();
      return;
    case Page::Talk:  // the same, over its rows
      g_drag = ay > ax && menuScrolls(g_y0) ? Drag::Scroll : Drag::Away;
      menuHold();
      return;
    default: g_drag = Drag::Dead; return;
  }
}

// how far a pull has come, 0 to 1
float pulled(float dx, float dy) {
  float d = -dx / kPull;
  if (g_side == glass::From::Top) d = dy / kPullDown;
  else if (g_side == glass::From::Ten) d = inward(dx, dy) / kPull;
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
      // past an end it gives a little
      if (g.page == Page::Titles) {
        const float to = g_hold - dy, in = listIn(to);
        g.list = in + constrain((to - in) * 0.3f, -16.0f, 16.0f);
        break;
      }
      if (g.page == Page::Alerts) {
        const float to = g_hold - dy, in = alertsIn(to);
        g.alerts = in + constrain((to - in) * 0.3f, -16.0f, 16.0f);
        break;
      }
      const float to = g_hold - dy / kPitch, in = rollIn(to);
      g.roll = g_rollTo = in + constrain((to - in) * 0.3f, -0.4f, 0.4f);
      break;
    }
    case Drag::Scroll:
      if (g.page == Page::Card) cardScroll(dy);
      else if (answering()) answerScroll(dy);
      else if (g.page == Page::Talk) menuScroll(dy);
      else settingsScroll(dy);
      break;
    case Drag::Along: cardMove(lroundf(-dy / kPitch)); break;
    case Drag::Usage: {
      // Left or up brings the next gauge out to the rim. Past either end the
      // page itself goes with the finger.
      const float to = g_hold - (g_across ? dx : dy) / kNext, last = max(0, snap().usageCount - 1);
      g.usage = constrain(to, 0.0f, last);
      const float past = fabsf(to - g.usage) * kNext;
      if (past > 0 || g_past) g.open = g_slideTo = g_slideFrom = constrain(1 - past / kPull, 0.0f, 1.0f);
      g_past = past > 0;
      break;
    }
    default: break;
  }
}

void lifted(float dx, float dy) {
  switch (g_drag) {
    case Drag::Open: slide(g.open > 0.2f ? 1 : 0); break;
    case Drag::Close: slide(g.open < 0.8f ? 0 : 1); break;
    case Drag::Away:
      if (hypotf(dx, dy) >= kSwipe) close();
      break;
    case Drag::Roll: g_rollTo = rollIn(roundf(g.roll)); break;
    case Drag::Along: cardLet(); break;
    case Drag::Scroll:
      if (g.page == Page::Settings) settingsThrow();
      break;
    case Drag::Usage: {
      const float v = g_across ? dx : dy;
      const int last = max(0, static_cast<int>(snap().usageCount) - 1);
      if (g_past) {
        g_past = false;
        g.usageAt = v < 0 ? last : 0;
        slide(g.open < 1 - 30 / kPull ? 0 : 1);
        break;
      }
      if (fabsf(v) < 30) break;
      // a short quick one goes one on, a long one as far as it went
      const int to = lroundf(g.usage);
      g.usageAt = constrain(v < 0 ? max(g.usageAt + 1, to) : min(g.usageAt - 1, to), 0, last);
      break;
    }
    default: break;
  }
}

// the finger is there no more for this, and it was no tap
void letGo() {
  if (!g_down) return;
  g_down = false;
  g.held = 0;
  settingsLet();
  lifted(0, 0);
}

// the chat at the rim under a tap here, or -1
int chatAt(float x, float y) {
  if (bannerOn() || transferOn() || x <= chatX((y - kC) / kPitch) - 80) return -1;  // they are not drawn then
  return chatNear(y);
}

// What a finger that comes down is on, by name: what it does as it lifts is for that.
void aim(float x, float y) {
  // a page more than half closed: tapped() gives the tap to the main screen
  const Page page = g_leaving && g.open < 0.5f ? Page::Main : g.page;
  g_downPage = page;
  g_downKey[0] = 0;
  g_downAlert = {};
  if (page == Page::Main || page == Page::Titles) {
    const int c = page == Page::Main ? chatAt(x, y) : listNear(y);
    if (c >= 0) strlcpy(g_downKey, snap().rows[c].key, sizeof(g_downKey));
  } else if (page == Page::Alerts) {
    kit::Alert all[kit::kAlertMost];
    kit::alerts(snap(), cards(), all);
    const int i = alertNear(y);
    if (i >= 0) g_downAlert = all[i];
  }
}

// the chat it came down on, where it is now: false, it was on none
bool aimedCard() {
  if (!*g_downKey) return false;
  for (int i = 0; i < snap().rowCount; i++) {
    if (strcmp(snap().rows[i].key, g_downKey)) continue;
    openCard(i);
    break;
  }
  return true;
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
    case Page::Main: {
      if (aimedCard()) return;
      const bool banner = bannerOn();
      if (banner) bannerStop();
      if (y < 60) return open(Page::Alerts);
      if (x < 110 && y < 290 && snap().usageCount) return openUsage(usageOrder(0));
      if (y < 110 && hypotf(x - kC, y - kC) > 160) return open(Page::Alerts);  // their boxes, along the rim
      if (banner) return;
      if (lineOn()) lineTap(g_fingerAt);
      else if (saying()) sayStop();
      else menuAsk();
      return;
    }
    case Page::Titles: {
      if (!aimedCard()) close();
      return;
    }
    case Page::Alerts: {
      if (!g_downAlert.id) return close();
      kit::Alert all[kit::kAlertMost];
      const int n = kit::alerts(snap(), cards(), all);
      for (int i = 0; i < n; i++) {
        if (all[i].kind == g_downAlert.kind && all[i].id == g_downAlert.id) return openAlert(all[i]);
      }
      return;
    }
    case Page::Usage:
      if (hypotf(x - kAskAt.x, y - kAskAt.y) < 38) {
        keyPress(Key::Ask);
        cqlink::tcp::act("usage-ask", "", "");
      } else if (x < 260 && y < 345 && waitHas(usageOrder(g.usageAt))) {
        waitOpen(usageOrder(g.usageAt));
        open(Page::Wait);
      } else {
        close();
      }
      return;
    case Page::Card: {
      if (g_keyCloses) return;  // on its way out it takes no more
      if (cardNewest(x, y)) return;
      Key k;
      if (keyAt(x, y, k)) {
        if (k == Key::Archive || k == Key::Delete) return;  // held, not tapped
        cardAct(k);
        g_keyCloses = k == Key::Open;
        return;
      }
      if (y > 335 || (x > 380 && y > 100)) return;  // a key that cannot be pressed, or the rim
      close();
      return;
    }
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
      if (menuTap(x, y, g_fingerAt)) close();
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
    g_closeAt = 0;
    g_hasKey = g.page == Page::Card && keyAt(g_x0, g_y0, g.heldKey);
    g_middle = g.page == Page::Main && hypotf(g_x0 - kC, g_y0 - kC) < 110;
    g_hasAllow = g.page == Page::Permit && answerAllowAt(g_x0, g_y0, g_fingerAt);
    if (g.page == Page::Settings && !g_leaving) settingsDown(g_x0, g_y0);
    aim(g_x0, g_y0);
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
    g_hasKey = g_middle = g_hasAllow = false;
    settingsLet();
    if (g_leaving && g.page != Page::Main) gone();  // the swipe is for the main screen
    judge(dx, dy);
    if (g_drag == Drag::Dead && way < kSure) g_drag = Drag::None;  // a finger often sets off askew
    if (g_drag == Drag::Roll || g_drag == Drag::Scroll) {  // or it would jump by the slop
      const float slop = copysignf(min(fabsf(dy), kSlop), dy);
      g_y0 += slop, dy -= slop;
    }
  }
  if (g_slideTo <= 0) g_hasKey = g_hasAllow = false;  // BOOT closed the page under the finger
  if (t.down) {
    const uint32_t held = g.ms - g_downAt;
    const bool slow = g_hasKey && (g.heldKey == Key::Archive || g.heldKey == Key::Delete);
    g.held = slow || g_hasAllow ? min(1.0f, held / static_cast<float>(kHoldMs)) : 0;
    if (g_drag == Drag::None && held >= kHoldMs && (slow || g_middle || g_hasAllow)) {
      g_down = false;
      g.held = 0;
      if (g_hasAllow) {
        answerAllow(g_fingerAt);  // the page stays, and says what became of it
      } else if (slow) {
        cardAct(g.heldKey);
        g_keyCloses = true;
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
    moved(dx, dy);
    return;
  }
  g_down = false;
  g.held = 0;
#if CHATQ_DEV
  trace::note("gesture page %d open %.2f%s, from %.0f,%.0f by %.0f,%.0f in %lu ms: %s %d", static_cast<int>(g.page), g.open,
              bannerOn() ? " banner" : saying() ? " said" : lineOn() ? " line" : "", g_x0, g_y0, dx, dy,
              static_cast<unsigned long>(g.ms - g_downAt), g_drag != Drag::None ? "drag" : g_strayed ? "nothing" : "tap",
              static_cast<int>(g_drag));
#endif
  if (g_drag == Drag::None) {
    // on a page mostly gone when the finger came, it is for what is under it
    if (!g_strayed && g_leaving && g_openAt < 0.5f && g.page != Page::Main) gone();
    if (!g_strayed) tapped(g_x0, g_y0);
    settingsLet();
    return;
  }
  moved(dx, dy);  // its last way may not have been seen: a page was being drawn
  lifted(dx, dy);
}

// the ring round a key that is held
void ringTick() {
  static int was = 0;
  const int now = lroundf(g.held * 24);
  if (now == was) return;
  was = now;
  if (g.page == Page::Permit) return answerHeld();
  const pen::Pt p = pen::at(191, g.heldKey == Key::Archive ? 168.5f : 146);
  glass::dirty(glass::Over, pen::area(p.x - 26, p.y - 26, 52, 52));
}

// ---- the dark behind the words, row by row

float g_dark = 0;  // the page's share

float ramp(float y, float from, float full) { return constrain((y - from) / (full - from), 0.0f, 1.0f); }

uint8_t darkAt(int y) {
  // the rows of the flat layer that show at this one
  float x, f;
  glass::flatOf(static_cast<int>(kC), y, x, f);
  float d = 0;
  switch (g.page) {
    // the whole picture, so no line has a dark ground of its own
    case Page::Titles:
    case Page::Alerts: d = 0.55f; break;
    case Page::Card:
    case Page::Settings: d = 0.7f; break;
    case Page::Wait: d = 0.9f * ramp(f, 268, 316); break;
    case Page::Face: d = 1; break;
    default: break;  // a spoken line and its replies have no dark ground: pen::said()
  }
  d *= g_dark;
  return lroundf(d * 32);
}

const char* mood() {
  if (bannerOn()) return bannerMood();
  if (const char* m = talkMood()) return m;
  if (g.page == Page::Ask || saying()) return "pleased";
  const char* m = snap().mood;
  // the PC's is sad for as long as a chat waits; here only as it begins to
  if (!strcmp(m, "sad") && snap().counts.waiting > 0 && !snap().hasAsk && g.ms - g_waitAt >= kSadMs) {
    bool out = false;
    for (int i = 0; i < snap().usageCount; i++) out = out || limitedAt(i);
    if (!out) return snap().counts.busy > 0 ? "ready" : "idle";
  }
  return m;
}

// the provider whose gauge is at the rim: the page stays with it when the order changes
char g_gaugeOf[cqlink::kWordSize] = "";

void newSnap() {
  const int32_t w = g.m.linked ? snap().counts.waiting : -1;
  if (w > g_waiting) g_waitAt = g.ms;
  g_waiting = w;
  mainSnap();
  for (int i = 0; i < snap().usageCount; i++) {
    if (g.page != Page::Usage || g_down || strcmp(snap().usage[usageOrder(i)].provider, g_gaugeOf)) continue;
    g.usage += i - g.usageAt;
    g.usageAt = i;
    break;
  }
  const int last = max(0, static_cast<int>(snap().usageCount) - 1);
  if (g.usageAt > last) g.usage = g.usageAt = last;
  if (g.m.linked != g_linked || !rolls()) g_rollTo = g.roll = restRoll();
  else if (!g_down) g_rollTo = rollIn(g_rollTo);
  g_linked = g.m.linked;
  if (!g.m.linked) answerForget();
  // the settings stay: the WiFi is put right there
  if (!g.m.linked && g.page != Page::Settings && g.page != Page::Face) close();
}

}  // namespace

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
  lv_obj_t* holder = kit::screen();  // never shown: glass draws the character
  g_ready = cardBegin() && answerBegin() && talkBegin() && glass::begin(skin::player::build(holder));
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
    talkCover();  // the screen that comes is over them
    glass::leave();
    return;
  }
  g_down = false;
  g_touches = ui::touch().count;  // one already down is not for this
  glass::take();
}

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
  keyTick();
  touches();
  trace::mark("touch");

  if (g.open != g_slideTo) {
    const float k = static_cast<int32_t>(g.ms - g_slideAt) / static_cast<float>(kSlideMs);
    g.open = k >= 1 ? g_slideTo : pen::mix(g_slideFrom, g_slideTo, pen::ease(k));
  }
  if (g.page != Page::Main && g.open <= 0 && g_slideTo <= 0 && !g_down) gone();
  if (!g_down && g.roll != g_rollTo) {
    g.roll += (g_rollTo - g.roll) * eased;
    if (!g.anim || fabsf(g_rollTo - g.roll) < 0.01f) g.roll = g_rollTo;
  }
  if (const float in = listIn(g.list); !g_down && g.list != in) {
    g.list += (in - g.list) * eased;
    if (!g.anim || fabsf(in - g.list) < 0.5f) g.list = in;
  }
  if (const float in = alertsIn(g.alerts); !g_down && g.alerts != in) {
    g.alerts += (in - g.alerts) * eased;
    if (!g.anim || fabsf(in - g.alerts) < 0.5f) g.alerts = in;
  }
  if (!g_down && g.usage != g.usageAt) {
    g.usage += (g.usageAt - g.usage) * eased;
    if (!g.anim || fabsf(g.usageAt - g.usage) < 0.01f) g.usage = g.usageAt;
  }
  if (g_closeAt && static_cast<int32_t>(g.ms - g_closeAt) >= 0) close();
  if (g_keyCloses && !keyBlinks()) close();
  if (g_chargeAt && g.ms - g_chargeAt >= kChargeMs) {
    g_chargeAt = 0;
    if (g_rest) faceOpen(false);
    else if (g.page == Page::Face) close();
  }

  tickPage();
  // ARCHIVE and DELETE close the card with the snapshot just before their
  // banner: it waits until the card is gone
  const bool closing = g_keyCloses || (g.page != Page::Main && g_slideTo == 0 && !g_down);
  static cqlink::Ev ev;
  // nor does one come under a finger, or while the menu that was tapped for is on its way
  if (!closing && !ui::touching() && !menuAsked() && nextEv(ev) && g.page == Page::Main && g.anim && !ui::dark()) {
    sayStop();
    talkCover();
    bannerStart(ev.kind, ev.key, ev.title);
  }
  const int level = ui::touching() ? -1 : levelUp();
  if (level >= 0 && g.page == Page::Main && !bannerOn()) {
    openUsage(level);
    g_closeAt = (g.ms + kLevelPageMs) | 1;  // never 0
  }
  if (*foot && g.page == Page::Main && !saying() && !lineOn()) say(foot);
  talkTick();
  if (!g_down && menuCame()) openTalk();

  const int shown = g.usageAt;
  if (shown < snap().usageCount) strlcpy(g_gaugeOf, snap().usage[usageOrder(shown)].provider, sizeof(g_gaugeOf));

  if (g.page != Page::Titles) mainTick();
  bannerTick();
  uint32_t landed = skin::store::generation();
  wlan::State air = wlan::state();
#if CHATQ_DEV
  landed += g_demoLanded;
  if (g_demo && g_demoAir >= 0) air = static_cast<wlan::State>(g_demoAir);
#endif
  transferTick(landed, air);
  if (g.page == Page::Card || g.page == Page::Permit) ringTick();

  glass::reveal(g_side, g.open);
  g_dark = g.open;
  glass::dim(darkAt);
  if (g.page == Page::Face && g.open >= 1) glass::still();  // the character is not seen, nor drawn
  glass::tick(mood());
}

int bright() { return g.bright; }

void home() { close(); }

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
  if (!g_ready || !g_shown || ui::touching() || (g.page != Page::Main && g.page != Page::Face) || bannerOn()) return false;
  g.ms = millis();
  g_chargeAt = g.ms | 1;
  faceOpen(true);
  if (g.page != Page::Face || g_slideTo <= 0) openNow(Page::Face);
  return true;
}

bool charging() { return g_chargeAt; }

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
  if (bannerOn() || saying() || lineOn()) {
    bannerStop();
    sayStop();
    lineStop("dismissed");
    return true;
  }
  return false;
}

void openAsk(kit::AlertKind kind, uint32_t id) {
  if (kind == kit::AlertKind::Permit || kind == kit::AlertKind::Question) {
    g.ms = millis();
    answerOpen(kind, id);
    open(kind == kit::AlertKind::Permit ? Page::Permit : Page::Question);
    return;
  }
  askOpen(kind, id);
  open(Page::Ask);
}

bool asking() { return (g.page == Page::Ask || answering()) && g_slideTo > 0; }
uint32_t askId() { return answering() ? answerId() : askNow(); }
kit::AlertKind askKind() { return answering() ? answerKind() : askNowKind(); }
bool busy() { return g.page != Page::Main || bannerOn() || g_down; }
bool talking() { return g.page == Page::Talk && !g_down; }

#if CHATQ_DEV
int demoWhen = -1;
bool demoing() { return g_demo != nullptr; }

void demo(int step) {
  if (!g_ready) return;
  if (!g_demo) {
    g_demo = static_cast<cqlink::Snapshot*>(cqlink::psAlloc(sizeof(cqlink::Snapshot)));
    memset(g_demo, 0, sizeof(*g_demo));
    cqlink::Snapshot& s = *g_demo;
    const int64_t now = g.m.utcMs ? g.m.utcMs : 1766480000000LL + millis();
    g.m.utcMs = now;
    static const struct {
      const char *sign, *mark, *project, *title;
      int min;
      bool down;
    } kChats[] = {{"need", "panel", "chatq", "Which icon for a queued run?", 23, false},
                  {"unread", "term", "viewer", "Tidy the release notes", 72, false},
                  {"work", "term", "overlay", "Port the card to the round screen", 41, false},
                  {"work", "panel", "firmware", "Read the touch controller", 7, false},
                  {"queue", "run", "site", "야간 테스트 실행", 18, true},
                  {"done", "panel", "chatq", "Rename the settings keys", 125, false},
                  {"cut", "term", "viewer", "Export the weekly report", 220, true}};
    for (const auto& c : kChats) {
      cqlink::Row& r = s.rows[s.rowCount++];
      snprintf(r.key, sizeof(r.key), "demo-%d", s.rowCount);
      strlcpy(r.sign, c.sign, sizeof(r.sign));
      strlcpy(r.mark, c.mark, sizeof(r.mark));
      strlcpy(r.project, c.project, sizeof(r.project));
      strlcpy(r.title, c.title, sizeof(r.title));
      (c.down ? r.clockTo : r.clockFrom) = now + (c.down ? 1 : -1) * c.min * 60000LL;
      r.since = now - c.min * 60000LL;
      r.acts = cqlink::kActOpen | cqlink::kActArchive | (s.rowCount == 2 ? cqlink::kActRead : cqlink::kActUnread) |
               (s.rowCount != 1 ? cqlink::kActDelete : 0);
    }
    cqlink::groupRows(s);
    static const struct {
      const char* name;
      int five, week, resets;
      float gone;
    } kUse[] = {{"claude", 62, 41, 110, 0.63f}, {"codex", 28, 77, 185, 0.38f}, {"copilot", 100, 55, 34, 0.89f}};
    for (const auto& u : kUse) {
      cqlink::Usage& o = s.usage[s.usageCount++];
      strlcpy(o.provider, u.name, sizeof(o.provider));
      o.windowCount = 2;
      strlcpy(o.windows[0].label, "5H", sizeof(o.windows[0].label));
      strlcpy(o.windows[1].label, "WEEK", sizeof(o.windows[1].label));
      o.windows[0].pct = u.five;
      o.windows[1].pct = u.week;
      o.windows[0].reset = o.expReset = now + u.resets * 60000LL;
      o.windows[0].limited = u.five >= 100;
      o.expLen = u.resets * 60000LL / (1 - u.gone);
      o.asof = now - 12 * 60000LL;
    }
    s.reloadCount = 1;
    strlcpy(s.reloads[0].key, "1:demo", sizeof(s.reloads[0].key));
    strlcpy(s.reloads[0].window, "viewer", sizeof(s.reloads[0].window));
    s.reloads[0].seen = now;
    strlcpy(s.reloads[0].text, "viewer needs a reload for the new extension", sizeof(s.reloads[0].text));
    static const char* const kNote[][4] = {{"MEMORY", "88% used", "dim", "88%"},
                                           {"STATUS", "Claude: elevated errors", "dim", ""},
                                           {"WATCHER", "watcher stopped", "error", ""}};
    for (const auto& t : kNote) {
      cqlink::Note& o = s.notes[s.noteCount++];
      strlcpy(o.word, t[0], sizeof(o.word));
      strlcpy(o.text, t[1], sizeof(o.text));
      strlcpy(o.tone, t[2], sizeof(o.tone));
      strlcpy(o.fig, t[3], sizeof(o.fig));
      o.lit = *o.fig ? 88 : 100;
      o.red = !strcmp(o.tone, "error");
    }
    strlcpy(s.mood, "idle", sizeof(s.mood));
    cardDemo();
    g_demoCards = static_cast<cqlink::Cards*>(cqlink::psAlloc(sizeof(cqlink::Cards)));
    answerDemo(*g_demoCards, now);
    return;
  }
  g_demoAir = -1;
  kit::Alert all[kit::kAlertMost];
  switch (step) {
    case 1: bannerStart("new", "demo-5", "야간 테스트 실행"); break;
    case 2: bannerStart("done", "demo-2", "Tidy the release notes"); break;
    case 3: bannerStart("failed", "demo-6", "Rename the settings keys"); break;
    case 4:
      strlcpy(g_demo->rows[3].sign, "unread", sizeof(g_demo->rows[3].sign));
      g_seq = 0;
      break;
    case 5:  // its reset is a moment off
      g_demo->usage[2].expReset = g.m.utcMs + 500;
      g_demo->usage[2].windows[0].pct -= 25;
      g_demo->usage[2].windows[0].limited = false;
      g_seq = 0;
      break;
    case 6:
      g_demo->usage[2].windows[0].pct = min<int32_t>(100, g_demo->usage[2].windows[0].pct + 25);
      g_seq = 0;
      break;
    case 7:
      g_demo->reloads[0].seen = g.m.utcMs;
      [[fallthrough]];
    case 13:    // the permit
    case 14: {  // the questions
      const kit::AlertKind want = step == 13   ? kit::AlertKind::Permit
                                  : step == 14 ? kit::AlertKind::Question
                                               : kit::AlertKind::Reload;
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
    case 34:  // OPEN on the card or ASK on the usage page pressed, with nothing sent
      keyPress(g.page == Page::Usage ? Key::Ask : Key::Open);
      g_keyCloses = g.page == Page::Card;
      break;
    case 25:  // a reset nobody is held up by
      waitOpen(0);
      open(Page::Wait);
      break;
    case 8:
      waitOpen(2);
      open(Page::Wait);
      break;
    case 9:
      settingsOpen();
      open(Page::Settings);
      break;
    case 10:  // a key held on the card
      g.heldKey = Key::Archive;
      g.held = 0.6f;
      break;
    case 11: g_demoSkin = g_demoSkin ? 0 : millis() | 1; break;
    case 12:  // the open card's chat archived: its row goes, and the banner comes
      if (const cqlink::Row* row = g.page == Page::Card ? cardRow() : nullptr) {
        const int i = row - g_demo->rows;
        memmove(&g_demo->rows[i], &g_demo->rows[i + 1], (--g_demo->rowCount - i) * sizeof(cqlink::Row));
      }
      g_seq = 0;
      g_demoEv = true;
      break;
    case 19: g_demoAir = static_cast<int>(wlan::State::Connecting); break;
    case 20: g_demoAir = static_cast<int>(wlan::State::Joined); break;
    case 21: g_demoAir = static_cast<int>(wlan::State::WrongPassword); break;
    case 22:  // as many chats as there can be
      while (g_demo->rowCount < cqlink::kRows) {
        const int i = g_demo->rowCount++;
        g_demo->rows[i] = g_demo->rows[i - 7];
        snprintf(g_demo->rows[i].key, sizeof(g_demo->rows[i].key), "demo-%d", i + 1);
      }
      cqlink::groupRows(*g_demo);
      g_seq = 0;
      break;
    case 15:  // a line of two boxes
    case 16:  // the menu's hub
    case 17:  // a box with no rows
    case 18:  // nine long rows
      gone();
      if (talkDemo(step)) openTalk();
      break;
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
