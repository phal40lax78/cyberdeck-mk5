// The one screen for pairing and for a new WiFi (desk-device-spec 8.2, Pair):
// the 6-digit code to type at the PC, and with it, opened from Settings, the code a
// phone joins the hotspot by (sys/hotspot.h), then how that goes, each failure
// in words. Plain LVGL, not bent: a camera is to read the code. Loop task only.
#pragma once

#include <lvgl.h>

#include "../sys/hotspot.h"

namespace joining {

struct Now {
  const char* code;     // for the PC, "" when none is live
  bool hotspot;         // opened from Settings: a phone can add a WiFi, and there is a way back
  bool shut;            // the hotspot's time is over
  uint32_t left, most;  // that time, ms
  bool moving;          // animations are on
};

lv_obj_t* build(lv_event_cb_t touched);  // the screen, `touched` its LV_EVENT_CLICKED
void opened();                           // the hotspot opens: nothing of the last time is left
void fill(const spot::View& v, const Now& now);  // once a loop

#if CHATQ_PANEL
void recolour();  // the theme has changed
#endif

bool scanned();   // a code is on show for a camera
bool canRetry();  // a tap opens the hotspot anew
constexpr int kHeadEnds = 74;  // a tap above it goes back

}  // namespace joining
