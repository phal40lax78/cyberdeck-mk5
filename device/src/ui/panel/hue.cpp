// Panel view's colours: the PC's theme (native/overlay/src/look.rs), sent in `cfg`
// (desk-device-spec 6.4) and kept, so that the start and a board with no PC wear it too.
#include <string.h>

#include "../../sys/nvs.h"
#include "panel.h"

namespace hud {
namespace panel {

namespace {

// look.rs's dark one: what a board wears that no PC has told
constexpr cqlink::Look kDarkLook = {
    0xFFE2DCCF, 0xFF9A95A3, 0xFF6E697C, 0xFF5EF6FF, 0xF20E0E17, 0x555EF6FF, 0x2EE2DCCF, 0x17E2DCCF, 0xFF050508,
    0x705EF6FF, 0xFFF0B537, 0xFFF0B537, 0xFFF0B537, 0xFF1DED83, 0xFF4EA1FF, 0xFF6E7283, 0xFFB48CFF, 0xFFF75049,
    56,         26};

cqlink::Look g_worn{};
#if CHATQ_DEV
bool g_sample = false;
#endif

Tint tintOf(uint32_t argb) { return {argb & 0xFFFFFF, static_cast<uint8_t>(argb >> 24)}; }

// The glass cuts a colour to RGB565 and does not round: half a step more, and the
// nearest is what is seen.
uint32_t rounded(uint32_t rgb) {
  const uint32_t r = min<uint32_t>((rgb >> 16 & 255) + 4, 255), g = min<uint32_t>((rgb >> 8 & 255) + 2, 255),
                 b = min<uint32_t>((rgb & 255) + 4, 255);
  return r << 16 | g << 8 | b;
}

void put(const cqlink::Look& look) {
  constexpr uint32_t kRgb = 0xFFFFFF;
  g_worn = look;
  hue.text = look.text & kRgb;
  hue.dim = look.dim & kRgb;
  hue.faint = look.faint & kRgb;
  hue.accent = look.accent & kRgb;
  hue.exp = blend(hue.accent, hue.text, 0.43f);  // between the gauge's own and the words
  hue.under = look.frame & kRgb;
  hue.frame = rounded(hue.under);
  hue.input = look.input & kRgb;
  hue.red = look.cutoff & kRgb;
  hue.amber = look.waiting & kRgb;
  hue.warn = look.warn & kRgb;
  hue.near = look.warning & kRgb;
  hue.busy = look.busy & kRgb;
  hue.running = look.running & kRgb;
  hue.grey = look.idle & kRgb;
  hue.queued = look.queued & kRgb;
  hue.bin = 0xE06C60;  // fixed on the PC too
  hue.ink = 0;
  hue.edge = tintOf(look.edge);
  hue.box = tintOf(look.inputEdge);
  hue.track = tintOf(look.track);
  hue.ghost = tintOf(look.ghost);
  hue.washNeed = look.washNeed;
  hue.washWork = look.washWork;
  hue.light = lightness(hue.under) > 128;
  hueSeq++;
}

void putOn(const cqlink::Look& look) {
  if (!memcmp(&look, &g_worn, sizeof(look))) return;
  put(look);
  glass::dirty(glass::Base);
  glass::dirty(glass::Over);
}

}  // namespace

Hue hue{};
uint32_t hueSeq = 0;

uint32_t blend(uint32_t a, uint32_t b, float k) {
  uint32_t out = 0;
  for (int s = 0; s <= 16; s += 8) {
    const float x = a >> s & 255, y = b >> s & 255;
    out |= static_cast<uint32_t>(lroundf(x + (y - x) * k)) << s;
  }
  return out;
}

int lightness(uint32_t rgb) { return ((rgb >> 16 & 255) * 77 + (rgb >> 8 & 255) * 150 + (rgb & 255) * 29) >> 8; }

void wearSaved() {
  cqlink::Look look;
  put(store::look(look) ? look : kDarkLook);
}

void wear(const cqlink::Look& look) {
#if CHATQ_DEV
  if (g_sample) return;
#endif
  if (!memcmp(&look, &g_worn, sizeof(look))) return;
  putOn(look);
  store::saveLook(look);
}

#if CHATQ_DEV
void sampleLook(int which) {
  // look.rs's light one, and what vstheme.rs makes of "Default High Contrast"
  static constexpr cqlink::Look kLight = {
      0xFF1F2328, 0xFF57606A, 0xFF8C959F, 0xFF0969DA, 0xF2FAFAFB, 0x26000000, 0x1F000000, 0x0E000000, 0xFFFFFFFF,
      0x40000000, 0xFFC98A00, 0xFFBF8700, 0xFF9A6700, 0xFF1A8F4C, 0xFF1F6FEB, 0xFF8C959F, 0xFF8250DF, 0xFFCF222E,
      38,         20};
  g_sample = which > 0;
  if (which == 1) return putOn(kDarkLook);
  if (which == 2) return putOn(kLight);
  if (which == 3) {
    cqlink::Look high = kDarkLook;
    high.text = 0xFFFFFFFF;
    high.accent = 0xFF6FC3DF;
    high.frame = 0xF2000000;
    high.edge = 0x556FC3DF;
    high.input = 0xFF000000;
    return putOn(high);
  }
  cqlink::Look look;
  putOn(store::look(look) ? look : kDarkLook);
}
#endif

}  // namespace panel
}  // namespace hud
