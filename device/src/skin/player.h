// The skin's character on the screen (desk-device-spec 9.5): a pack's frames,
// decoded by a task of its own into two RGB565 buffers in PSRAM and shown by the
// loop task as one LVGL image of 320x256.
#pragma once

#include <lvgl.h>

namespace skin {
namespace player {

// Loop task, once, after skin::store::begin() or before it. The image is a
// child of `parent`, centred and hidden until a frame is there; whoever draws
// the screen may move, scale or cover it.
lv_obj_t* build(lv_obj_t* parent);
// The pack to wear, as `cfg` says it; "" for no word yet. One the device has
// not got leaves what was worn before.
void wear(const char* id);
// Once a loop while the image's screen is on show. True: a pack is worn and its
// character is drawn. False: nothing to show, the caller draws the plain face.
bool tick(const char* mood);

}  // namespace player
}  // namespace skin
