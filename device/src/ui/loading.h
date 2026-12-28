// What the glass shows while the board starts: Character view's loading screen
// (draw_loading() in native/overlay/src/hud.rs), a ring over a bar, then
// BREACHING... in its box. In setup() only, after ui::init(); the first screen
// takes its place by itself.
#pragma once

namespace loading {

// So much of the start is done, 0 to 100. Drawn at once: nothing else draws yet.
void step(int percent);

// The box, for 0.7 s. The link task joins the WiFi meanwhile. With `still` its
// dots stand.
void chip(bool still);

}  // namespace loading
