#include "pack.h"

#include <ArduinoJson.h>
#include <stdlib.h>
#include <string.h>

#include "../link/mem.h"
#include "../link/snap.h"  // psramAllocator

namespace skin {

const char* const kMoodIds[kMoods] = {"idle", "ready", "pleased", "sad", "smug", "angry", "scared"};

Mood moodOf(const char* id) {
  for (int i = 0; i < kMoods; i++) {
    if (!strcmp(id, kMoodIds[i])) return static_cast<Mood>(i);
  }
  return Mood::None;
}

namespace {

constexpr uint32_t kBoxRgb = 0x0B0B12;  // the built-in skin's, for a pack with none
static_assert(sizeof(Frame) == 8, "the frame table is read straight into Frames");

uint32_t le32(const uint8_t* p) {
  return static_cast<uint32_t>(p[0]) | static_cast<uint32_t>(p[1]) << 8 | static_cast<uint32_t>(p[2]) << 16 |
         static_cast<uint32_t>(p[3]) << 24;
}

// "#rrggbb"
uint32_t rgbOf(const char* text, uint32_t other) {
  if (text[0] != '#' || strlen(text) != 7) return other;
  char* end;
  const uint32_t rgb = strtoul(text + 1, &end, 16);
  return *end ? other : rgb;
}

}  // namespace

// Every bound is tested by subtracting from what is already known to fit, so no
// sum of the file's 32-bit numbers can wrap.
bool Pack::load(const Source& from) {
  clear();
  uint8_t head[kHead];
  if (from.size < kHead + kHashSize || from.size > kFileMax || !from.read(from.ctx, 0, head, kHead)) return false;
  if (memcmp(head, "CQSK", 4) || head[4] != 1 || head[5] != 0) return false;
  const uint32_t m = le32(head + 8), n = le32(head + 12);
  const uint32_t end = from.size - kHashSize;  // the frames end here or before
  if (m > kManifestMax || m > end - kHead) return false;
  if (n > (kMoods + 1) * kFramesPerMood || n * 8 > end - kHead - m) return false;
  const uint32_t tableAt = kHead + m;
  const uint32_t framesAt = tableAt + 8 * n;

  JsonDocument doc(cqlink::psramAllocator());
  uint8_t* text = static_cast<uint8_t*>(cqlink::psAlloc(m));
  const bool parsed = text && from.read(from.ctx, kHead, text, m) &&
                      deserializeJson(doc, reinterpret_cast<const char*>(text), m) == DeserializationError::Ok;
  cqlink::psFree(text);
  if (!parsed) return false;

  frames_ = static_cast<Frame*>(cqlink::psAlloc((n ? n : 1) * sizeof(Frame)));
  count_ = n;
  bool ok = frames_ && (!n || from.read(from.ctx, tableAt, reinterpret_cast<uint8_t*>(frames_), 8 * n));
  for (uint32_t i = 0; ok && i < n; i++) {
    const Frame& f = frames_[i];
    ok = f.size && f.size <= kFrameMax && f.size <= end && f.at >= framesAt && f.at <= end - f.size;
  }

  const auto clipOf = [n](JsonVariantConst c, bool pingpong, Clip& k) {
    k = {c["first"] | UINT32_MAX, c["frames"] | 0u, c["fps"] | 0u, pingpong};
    return k.frames && k.frames <= kFramesPerMood && k.frames <= n && k.first <= n - k.frames && k.fps;
  };
  for (int i = 0; ok && i < kMoods; i++) {
    fallback_[i] = moodOf(doc["fallback"][kMoodIds[i]] | "");
    JsonVariantConst c = doc["moods"][kMoodIds[i]];
    if (c.isNull()) continue;
    const char* play = c["play"] | "";
    const bool pingpong = !strcmp(play, "pingpong");
    ok = clipOf(c, pingpong, clips_[i]) && (pingpong || !strcmp(play, "loop"));
  }
  if (ok && !doc["swap"].isNull()) ok = clipOf(doc["swap"], false, swap_);
  if (!ok) {
    clear();
    return false;
  }
  strlcpy(id_, doc["id"] | "", sizeof(id_));
  strlcpy(src_, doc["src"] | "", sizeof(src_));
  box_ = rgbOf(doc["colours"]["box"] | "", kBoxRgb);
  return true;
}

void Pack::clear() {
  cqlink::psFree(frames_);
  frames_ = nullptr;
  count_ = 0;
  id_[0] = src_[0] = 0;
  box_ = 0;
  for (Clip& c : clips_) c = {};
  swap_ = {};
}

Mood Pack::face(Mood want) const {
  auto has = [this](Mood m) { return m != Mood::None && clip(m).frames > 0; };
  if (has(want)) return want;
  if (want != Mood::None && has(fallback_[static_cast<int>(want)])) return fallback_[static_cast<int>(want)];
  if (has(Mood::Ready)) return Mood::Ready;
  return has(Mood::Idle) ? Mood::Idle : Mood::None;
}

uint32_t frameAt(bool pingpong, uint32_t frames, uint64_t step) {
  if (frames <= 1) return 0;
  if (!pingpong) return step % frames;
  const uint32_t period = 2 * (frames - 1);
  const uint32_t p = step % period;
  return p < frames ? p : period - p;
}

}  // namespace skin
