// What the glass shows while the board starts: Character view's loading screen
// (draw_loading() in native/overlay/src/hud.rs), a ring over a bar, then
// BREACHING... in its box. Panel view's is a chat's tile whose wheel turns on beside
// the percentage, over "starting". In setup() only, after ui::init(); the first
// screen takes its place by itself.
#pragma once

namespace loading {

// So much of the start is done, 0 to 100. Drawn at once: nothing else draws yet.
void step(int percent);

// The box, for 0.7 s. The link task joins the WiFi meanwhile. With `still` its
// dots stand. Panel view's firmware has no box: it returns at once.
void chip(bool still);

#if CHATQ_PANEL
// The restart's own page: the wheel turns once, or stands with `still`.
void rebooting(bool still);
#endif

}  // namespace loading
