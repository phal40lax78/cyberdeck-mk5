// The main screen and what opens over it (desk-device-spec 8.2, 8.3): usage at
// 10 o'clock, alerts at 12, the chats at the right, the character behind them;
// swiped or tapped, their pages. Drawn through glass.h. Loop task only.
#pragma once

#include <Arduino.h>

#include "../link/tcp.h"
#include "kit.h"

namespace hud {

struct Hooks {
  void (*pairOrWifi)();
  void (*forget)();  // asks first
  void (*restart)();
  void (*powerOff)();
};

// Once, after ui::init(). False: no memory, and it stays black.
bool build(const Hooks& hooks);

// It is to have the panel, or not.
void show(bool shown);

// Once a loop while shown. `foot` is a refusal to say or "".
void tick(const kit::Model& m, const cqlink::tcp::View& v, const char* foot);
int bright();  // the set brightness, also while a finger is changing it

void home();                                     // close what is open
bool back();                                     // one step; false: nothing was open
void openAsk(kit::AlertKind kind, uint32_t id);  // the ask, a reload, a permit or a question
bool asking();  // one of those pages is on show
uint32_t askId();
kit::AlertKind askKind();
bool busy();                                     // a page is open or a banner plays
void rest(bool on);  // the clock face in place of a dark screen; a touch ends it, and does nothing else
bool resting();
bool charge();       // a cable went in: how full the battery is, for a moment. False: something is open
bool charging();     // and that is on show
bool taking();       // a skin or a firmware arrives: nothing that comes by itself covers its bar
bool finished();     // a chat has finished, said once: it lights the screen
bool talking();                                  // the question menu: what opens by itself may open over it

#if CHATQ_DEV
void demo(int step);  // sample chats, for looking at the screens with no PC
bool demoing();
extern int demoWhen;     // Always on as a test has it, below 0 as it is set
#endif

}  // namespace hud
