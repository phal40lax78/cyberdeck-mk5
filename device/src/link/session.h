// The device's side of one connection (desk-device-spec 6.3): the handshake,
// then sealed frames until it ends. Bytes go in, events and bytes come out,
// so any carrier can use it; it touches no socket and reads no clock.
//
// A carrier calls start() on accept, feed() with what it has read, then
// tick(), and closes the connection once ended() is not End::None. Which of
// several connections is the proven one (the waiting room) is the carrier's.
#pragma once

#include <ArduinoJson.h>

#include "frame.h"
#include "seal.h"
#include "snap.h"

namespace cqlink {

constexpr uint32_t kDeadlineMs = 3000;  // accept to `ready`
constexpr uint32_t kSilenceMs = 15000;  // no frame of any kind

struct Hooks {
  void* ctx;
  // nonces and ivs: esp_fill_random on the device
  void (*random)(void* ctx, uint8_t* out, size_t n);
  // all of it, or false; a false ends the session
  bool (*write)(void* ctx, const uint8_t* data, size_t n);
};

enum class EventType : uint8_t { None, Ready, Message, File, Ended };

struct Event {
  EventType type = EventType::None;
  // Message: the body, good until the next feed() or the session's end
  JsonObjectConst msg;
  // File: a kind 2 frame's bytes, good as long as `msg` would be
  const uint8_t* data = nullptr;
  size_t size = 0;
  End why = End::None;  // Ended
};

// The clear bodies the other side sends: `hello` (field np) here, and the
// vectors run `welcome` (nd) through the same rules.
End readNonceBody(const uint8_t* body, size_t n, const char* t, const char* field, uint8_t nonce[16],
                  JsonDocument& doc);
End readProofBody(const uint8_t* body, size_t n, const char* t, uint8_t proof[32], JsonDocument& doc);

class Session {
 public:
  Session() = default;
  ~Session() { release(); }
  Session(const Session&) = delete;
  Session& operator=(const Session&) = delete;

  // `key` is L, or null when the device is not paired. False: no memory.
  bool start(const uint8_t* key, const Hooks& hooks, uint32_t now);
  // Takes bytes until there is one event or all are used; `used` says how
  // many. Call again with the rest.
  Event feed(const uint8_t* data, size_t n, size_t& used, uint32_t now);
  // the deadline, the stall rule and the silence rule; returns ended()
  End tick(uint32_t now);
  // one sealed JSON body, after `ready`
  bool send(const char* body, size_t n);
  // Whether a transfer is open: with none, a kind 2 frame ends the session. The
  // carrier counts the bytes, and ends it for one past the offered size.
  void fileOpen(bool open) { fileOpen_ = open; }
  // closed by the peer, replaced by a newer session, or a rule broken above.
  // Drops the keys and every buffer; the first reason stays.
  void end(End why);

  bool ready() const { return state_ == State::Ready; }
  End ended() const { return ended_; }
  // the reason of the PC's `bye`, "" otherwise
  const char* byeWhy() const { return byeWhy_; }

 private:
  enum class State : uint8_t { Hello, Proof, Ready };

  Event take(uint32_t now);
  void takeHello();
  Event takeReady();
  Event takeSealed();
  bool writeClear(const char* body, size_t n);
  Event over() const;
  void release();

  Hooks hooks_{};
  FrameReader reader_;
  State state_ = State::Hello;
  End ended_ = End::None;
  bool paired_ = false;
  bool fileOpen_ = false;
  uint8_t key_[32] = {};
  uint8_t pcProof_[32] = {};
  Way in_{}, out_{};
  uint64_t inCounter_ = 0, outCounter_ = 0;
  uint32_t started_ = 0, lastByte_ = 0, lastFrame_ = 0;
  uint8_t* rx_ = nullptr;     // the frame coming in: 512 bytes until `ready`
  uint8_t* plain_ = nullptr;  // its opened body
  uint8_t* tx_ = nullptr;     // a frame going out
  JsonDocument doc_{psramAllocator()};
  char byeWhy_[kWordSize] = {};
};

}  // namespace cqlink
