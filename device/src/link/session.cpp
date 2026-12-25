#include "session.h"

#include <string.h>

#include "mem.h"

namespace cqlink {

namespace {

constexpr size_t kPlainMax = kPcJsonMax - kSealOver;
constexpr size_t kTxMax = 4 + kDevJsonMax;
static_assert(kFileMax <= kPcJsonMax, "a kind 2 frame fits the receive buffer");

// a clear body: UTF-8, one JSON object whose `t` is `t`
bool clearBody(const uint8_t* body, size_t n, const char* t, JsonDocument& doc) {
  return parseBody(body, n, doc) && !strcmp(doc["t"] | "", t);
}

}  // namespace

End readNonceBody(const uint8_t* body, size_t n, const char* t, const char* field, uint8_t nonce[16],
                  JsonDocument& doc) {
  if (!clearBody(body, n, t, doc)) return End::Json;
  if (!doc["v"].is<int>() || doc["v"].as<int>() != 1) return End::V;
  return b64urlDecode(doc[field].as<const char*>(), nonce, 16) ? End::None : End::Nonce;
}

End readProofBody(const uint8_t* body, size_t n, const char* t, uint8_t proof[32], JsonDocument& doc) {
  if (!clearBody(body, n, t, doc)) return End::Json;
  return b64urlDecode(doc["p"].as<const char*>(), proof, 32) ? End::None : End::Proof;
}

bool Session::start(const uint8_t* key, const Hooks& hooks, uint32_t now) {
  release();
  hooks_ = hooks;
  state_ = State::Hello;
  ended_ = End::None;
  byeWhy_[0] = 0;
  fileOpen_ = false;
  inCounter_ = outCounter_ = 0;
  started_ = lastByte_ = lastFrame_ = now;
  paired_ = key != nullptr;
  if (key) memcpy(key_, key, 32);
  rx_ = static_cast<uint8_t*>(psAlloc(kClearMax));
  if (!rx_) {
    end(End::Failed);
    return false;
  }
  reader_.setBuffer(rx_, kClearMax);
  return true;
}

void Session::release() {
  wipe(key_, sizeof(key_));
  wipe(pcProof_, sizeof(pcProof_));
  wipe(&in_, sizeof(in_));
  wipe(&out_, sizeof(out_));
  reader_.setBuffer(nullptr, 0);
  psFree(rx_);
  psFree(plain_);
  psFree(tx_);
  rx_ = plain_ = tx_ = nullptr;
  doc_.clear();
}

void Session::end(End why) {
  if (ended_ != End::None) return;
  ended_ = why;
  state_ = State::Hello;
  release();
}

Event Session::over() const {
  Event e;
  e.type = EventType::Ended;
  e.why = ended_;
  return e;
}

End Session::tick(uint32_t now) {
  if (ended_ != End::None) return ended_;
  if (!ready() && now - started_ >= kDeadlineMs) end(End::Deadline);
  else if (reader_.midFrame() && now - lastByte_ >= kStallMs) end(End::Stall);
  // a long frame over Bluetooth takes more than that: the stall rule has it
  else if (ready() && !reader_.midFrame() && now - lastFrame_ > kSilenceMs) end(End::Silence);
  return ended_;
}

Event Session::feed(const uint8_t* data, size_t n, size_t& used, uint32_t now) {
  used = 0;
  // the deadline holds against a drip of bytes too
  if (ended_ == End::None && !ready() && now - started_ >= kDeadlineMs) end(End::Deadline);
  while (ended_ == End::None && used < n) {
    size_t took = 0;
    const End e = reader_.feed(data + used, n - used, took, From::Pc, ready());
    used += took;
    lastByte_ = now;
    if (e != End::None) {
      end(e);
      break;
    }
    if (!reader_.done()) break;
    lastFrame_ = now;
    const Event ev = take(now);
    if (ev.type != EventType::None) return ev;
  }
  if (ended_ != End::None) {
    used = n;
    return over();
  }
  return Event();
}

// one whole frame
Event Session::take(uint32_t now) {
  switch (state_) {
    case State::Hello:
      takeHello();
      return Event();
    case State::Proof:
      return takeReady();
    case State::Ready:
      return takeSealed();
  }
  return Event();
}

bool Session::writeClear(const char* body, size_t n) {
  uint8_t frame[128];
  const size_t len = clearFrame(reinterpret_cast<const uint8_t*>(body), n, frame, sizeof(frame));
  return len && hooks_.write(hooks_.ctx, frame, len);
}

void Session::takeHello() {
  const uint8_t* h = reader_.frame() + 1;
  const size_t hn = reader_.size() - 1;
  uint8_t np[16];
  const End e = readNonceBody(h, hn, "hello", "np", np, doc_);
  if (e != End::None) return end(e);
  if (!paired_) return end(End::Unpaired);

  uint8_t nd[16];
  hooks_.random(hooks_.ctx, nd, sizeof(nd));
  char welcome[64], proof[80];
  const size_t wn = welcomeBody(nd, welcome, sizeof(welcome));
  Derived d;
  if (!wn || !derive(key_, h, hn, reinterpret_cast<const uint8_t*>(welcome), wn, d)) return end(End::Failed);
  memcpy(pcProof_, d.pcProof, 32);
  in_ = d.pc;
  out_ = d.dev;
  const size_t pn = proofBody(d.devProof, proof, sizeof(proof));
  wipe(&d, sizeof(d));
  wipe(key_, sizeof(key_));
  reader_.next();
  state_ = State::Proof;
  if (!writeClear(welcome, wn) || !writeClear(proof, pn)) end(End::Io);
}

Event Session::takeReady() {
  uint8_t theirs[32];
  End e = readProofBody(reader_.frame() + 1, reader_.size() - 1, "ready", theirs, doc_);
  if (e == End::None && !sameBytes(theirs, pcProof_, 32)) e = End::Proof;
  if (e != End::None) {
    end(e);  // closed without a word
    return over();
  }
  // proven: only now the buffers a full-sized frame needs
  uint8_t* rx = static_cast<uint8_t*>(psAlloc(kPcJsonMax));
  plain_ = static_cast<uint8_t*>(psAlloc(kPlainMax));
  tx_ = static_cast<uint8_t*>(psAlloc(kTxMax));
  if (!rx || !plain_ || !tx_) {
    psFree(rx);
    end(End::Failed);
    return over();
  }
  psFree(rx_);
  rx_ = rx;
  reader_.setBuffer(rx_, kPcJsonMax);
  state_ = State::Ready;
  Event ev;
  ev.type = EventType::Ready;
  return ev;
}

Event Session::takeSealed() {
  const uint8_t kind = reader_.frame()[0];
  size_t n = 0;
  const End e = openFrame(in_, reader_.frame(), reader_.size(), inCounter_, plain_, kPlainMax, n);
  reader_.next();
  if (e != End::None) {
    end(e);
    return over();
  }
  inCounter_++;
  if (kind == kKindFile) {
    if (!fileOpen_) {
      end(End::Kind);
      return over();
    }
    Event ev;
    ev.type = EventType::File;
    ev.data = plain_;
    ev.size = n;
    return ev;
  }
  if (!parseBody(plain_, n, doc_)) {
    end(End::Json);
    return over();
  }
  JsonObjectConst msg = doc_.as<JsonObjectConst>();
  const char* t = msg["t"] | "";
  if (!strcmp(t, "bye")) {
    strlcpy(byeWhy_, msg["why"] | "", sizeof(byeWhy_));
    end(End::Bye);
    return over();
  }
  if (!strcmp(t, "ping")) {
    char pong[24];
    send(pong, writePong(pong, sizeof(pong)));
    return Event();
  }
  Event ev;
  ev.type = EventType::Message;
  ev.msg = msg;
  return ev;
}

bool Session::send(const char* body, size_t n) {
  if (!ready() || n == 0 || n > kBodyDevMax) return false;
  uint8_t iv[16];
  hooks_.random(hooks_.ctx, iv, sizeof(iv));
  const size_t len =
      sealFrame(out_, kKindJson, outCounter_, iv, reinterpret_cast<const uint8_t*>(body), n, tx_, kTxMax);
  if (!len) {
    end(End::Failed);
    return false;
  }
  outCounter_++;
  if (!hooks_.write(hooks_.ctx, tx_, len)) {
    end(End::Io);
    return false;
  }
  return true;
}

}  // namespace cqlink
