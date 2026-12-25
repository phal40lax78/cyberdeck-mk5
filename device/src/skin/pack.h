// A device pack (`.cqs`, desk-device-spec 9.3) read, and which frame of it is
// due (9.5). No file system and no LVGL here: the vectors run it on the board.
#pragma once

#include <stddef.h>
#include <stdint.h>

namespace skin {

constexpr int kW = 320, kH = 256;
constexpr int kMoods = 7;
constexpr uint32_t kFramesPerMood = 120;
constexpr uint32_t kFrameMax = 48 * 1024;
constexpr uint32_t kFileMax = 6 * 1024 * 1024;
constexpr uint32_t kManifestMax = 16 * 1024;
constexpr size_t kHead = 16;     // the bytes before the manifest
constexpr size_t kHashSize = 32;  // the last ones

// mood.rs's order; the ids are kMoodIds
enum class Mood : uint8_t { Idle, Ready, Pleased, Sad, Smug, Angry, Scared, None };
extern const char* const kMoodIds[kMoods];
Mood moodOf(const char* id);  // None for an unknown one

struct Clip {
  uint32_t first;
  uint32_t frames;  // 0: the pack has not this mood
  uint32_t fps;
  bool pingpong;
};

// Where any reader gets its bytes: true only when all n came.
struct Source {
  void* ctx;
  bool (*read)(void* ctx, uint32_t at, uint8_t* out, size_t n);
  uint32_t size;
};

struct Frame {
  uint32_t at;
  uint32_t size;
};

class Pack {
 public:
  Pack() = default;
  ~Pack() { clear(); }
  Pack(const Pack&) = delete;
  Pack& operator=(const Pack&) = delete;

  // The head, the manifest and the frame table, each bound checked against the
  // spec's limits and the file's size. False leaves it empty. The hash is not
  // read again: the transfer checked it.
  bool load(const Source& from);
  void clear();
  bool loaded() const { return frames_ != nullptr; }

  const char* id() const { return id_; }
  const char* src() const { return src_; }
  uint32_t box() const { return box_; }  // the ground colour, 0xRRGGBB
  // the face rule: the mood, else its fallback, else ready, else idle; None
  // when the pack has none of them
  Mood face(Mood want) const;
  // played once at a face change; frames 0: the pack has none
  const Clip& swap() const { return swap_; }
  const Clip& clip(Mood m) const { return clips_[static_cast<int>(m)]; }
  const Frame& frame(uint32_t i) const { return frames_[i]; }
  uint32_t count() const { return count_; }

 private:
  char id_[33] = {};
  char src_[17] = {};
  uint32_t box_ = 0;
  Clip clips_[kMoods] = {};
  Clip swap_ = {};
  Mood fallback_[kMoods] = {};
  Frame* frames_ = nullptr;  // PSRAM
  uint32_t count_ = 0;
};

// anim.rs's frame_at: `loop` is the step modulo the count, `pingpong` has a
// period of twice the count less two and shows neither end twice.
uint32_t frameAt(bool pingpong, uint32_t frames, uint64_t step);

}  // namespace skin
