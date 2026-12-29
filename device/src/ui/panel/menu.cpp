// What the three dots of a pulled tile open: the PC's trayicon::row_menu as a
// box, the chat's title and under it what the row's `acts` allow. The PC greys
// the rest and says why in a tip; with no pointer to rest on them they are left out.

#include "panel.h"

namespace hud {
namespace panel {

namespace {

constexpr uint32_t kGuardMs = 600;  // as hud_answer.cpp: a second tap, a finger already on its way

struct Item {
  uint8_t act;
  const char *name, *verb, *arg;
};
// the PC's Snooze submenu stands in the list itself; Continue is its card's reply
// (model::card_replies), which the card here has not
constexpr Item kItems[] = {
    {cqlink::kActContinue, "Continue", "continue", ""},
    {cqlink::kActDont, "Don't continue", "dont", ""},
    {cqlink::kActRead, "Mark read", "read", ""},
    {cqlink::kActUnread, "Mark unread", "unread", ""},
    {cqlink::kActSnooze, "Snooze 1 hour", "snooze", "1h"},
    {cqlink::kActSnooze, "Snooze 4 hours", "snooze", "4h"},
    {cqlink::kActSnooze, "Snooze until tomorrow, 08:00", "snooze", "tomorrow"},
    {cqlink::kActOpen, "Open", "open", ""},
    {cqlink::kActArchive, "Archive", "archive", ""},
};
constexpr int kItemCount = sizeof(kItems) / sizeof(kItems[0]);
static_assert(kItemCount <= Box::kRows, "a box has no room for them all");

Box* g_menu = nullptr;
char g_key[cqlink::kKeySize];  // the chat's: its place in the list may change
const Item* g_shown[kItemCount];
uint8_t g_acts = 0;
uint32_t g_laidAt = 0, g_look = 0;
float g_held = 0;

const cqlink::Row* found() {
  if (!g_menu || !*g_key) return nullptr;
  for (int i = 0; i < chats(); i++) {
    if (!strcmp(snap().rows[i].key, g_key)) return &snap().rows[i];
  }
  return nullptr;
}

uint32_t lookOf(const cqlink::Row& r) { return kit::idOf(r.title) * 31 + r.acts; }

void lay(const cqlink::Row& r, bool fresh) {
  static char title[sizeof(r.title) + 1];
  snprintf(title, sizeof(title), "\024%s", r.title);
  BoxRow rows[kItemCount];
  int n = 0;
  for (const Item& i : kItems) {
    if (!(r.acts & i.act)) continue;
    g_shown[n] = &i;
    rows[n++] = {i.name, false, false};
  }
  if (fresh || r.acts != g_acts) g_laidAt = g.ms;  // other items under a finger
  g_acts = r.acts;
  g_look = lookOf(r);
  boxLay(*g_menu, {"\005", title, "", rows, n, -1, false, kBoxL, kBoxR, kBoxFoot}, fresh);
  glass::dirty(glass::Over);
}

}  // namespace

void rowMenuOpen(int row) {
  g_key[0] = 0;
  if (!isChat(row) || (!g_menu && !(g_menu = boxNew()))) return;
  strlcpy(g_key, snap().rows[row].key, sizeof(g_key));
  lay(snap().rows[row], true);
}

bool rowMenuTick() {
  const cqlink::Row* r = found();
  if (!r) return false;
  if (lookOf(*r) != g_look) lay(*r, false);
  if (boxMoves(*g_menu)) glass::dirty(glass::Over, boxArea(*g_menu));
  return true;
}

bool rowMenuTap(float x, float y, uint32_t downAt) {
  if (!found()) return true;
  if (static_cast<int32_t>(downAt - g_laidAt) < static_cast<int32_t>(kGuardMs)) return false;
  const int i = boxRowAt(*g_menu, x, y);
  if (i >= 0) cqlink::tcp::act(g_shown[i]->verb, g_key, g_shown[i]->arg);
  return true;  // anywhere else closes it
}

bool rowMenuScrolls(float y) { return g_menu && boxScrolls(*g_menu, y); }

void rowMenuHold() {
  if (g_menu) g_held = g_menu->scroll;
}

void rowMenuScroll(float dy) {
  if (g_menu) boxPull(*g_menu, g_held - dy);
}

void drawRowMenu(lv_layer_t* l) {
  if (g_menu) boxDraw(l, *g_menu);
}

}  // namespace panel
}  // namespace hud
