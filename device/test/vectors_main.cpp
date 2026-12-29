// The link code and the pack reader against native/vectors, on the board
// (desk-device-spec 13.4):
// env esp32s3-175c-vectors. Every 5 s it prints, over USB, a line per failed case
// and then "vectors: N passed, M failed". No screen, no radio.
//
// The vectors_*.h are made by tools/vectors_to_c.py. The
// session's ends and the messages with no vector are held to the spec by the
// cases written here.
#include <Arduino.h>
#include <string.h>

#include <string>

#include "../src/link/mem.h"
#include "../src/link/packets.h"
#include "../src/link/session.h"
#include "../src/skin/pack.h"
#include "../src/sys/portal.h"
#include "../src/sys/rounds.h"
#include "../src/ui/pace.h"
#include "vectors_answer.h"
#include "vectors_link.h"
#include "vectors_pack.h"

using namespace cqlink;

namespace {

// ---- results

constexpr int kKept = 40;
char g_lines[kKept][200];
int g_passed = 0, g_failed = 0;

// `why` null is a pass
void result(const char* name, const char* why) {
  if (!why) {
    g_passed++;
    return;
  }
  if (g_failed < kKept) snprintf(g_lines[g_failed], sizeof(g_lines[0]), "FAIL %s: %s", name, why);
  g_failed++;
}

#define NEED(x)        \
  do {                 \
    if (!(x)) return #x; \
  } while (0)

// ---- bytes

constexpr size_t kBig = 70000;  // above the largest frame
constexpr size_t kText = 16384;  // above a dumped snapshot's size
uint8_t* g_frame;               // a frame under test
uint8_t* g_out;                 // one being made, or an opened body
uint8_t* g_reader;              // a FrameReader's buffer
char* g_dump;
Snapshot* g_snap;

int digit(char c) { return c <= '9' ? c - '0' : c - 'a' + 10; }

size_t unhex(const char* hex, uint8_t* out) {
  size_t n = 0;
  for (; hex[0] && hex[1]; hex += 2) out[n++] = static_cast<uint8_t>(digit(hex[0]) << 4 | digit(hex[1]));
  return n;
}

// the bytes are what the hex says
bool is(const uint8_t* got, size_t n, const char* hex) {
  if (strlen(hex) != n * 2) return false;
  for (size_t i = 0; i < n; i++) {
    if (got[i] != (digit(hex[2 * i]) << 4 | digit(hex[2 * i + 1]))) return false;
  }
  return true;
}

const uint8_t* bytes(const char* s) { return reinterpret_cast<const uint8_t*>(s); }

Way wayOf(const char* enc, const char* mac) {
  Way w;
  unhex(enc, w.enc);
  unhex(mac, w.mac);
  return w;
}

// ---- a session with a carrier made of arrays

struct Fake {
  uint8_t nd[16];
  int draws = 0;
  uint8_t out[1024];
  size_t n = 0;
};

void fakeRandom(void* ctx, uint8_t* out, size_t n) {
  Fake& f = *static_cast<Fake*>(ctx);
  // the first draw is the device's nonce, the rest are ivs
  if (f.draws++ == 0 && n == sizeof(f.nd)) memcpy(out, f.nd, n);
  else for (size_t i = 0; i < n; i++) out[i] = static_cast<uint8_t>(0x40 + i);
}

bool fakeWrite(void* ctx, const uint8_t* data, size_t n) {
  Fake& f = *static_cast<Fake*>(ctx);
  if (n > sizeof(f.out) - f.n) return false;
  memcpy(f.out + f.n, data, n);
  f.n += n;
  return true;
}

// to the first event, or all of it, in pieces of `step`
Event feed(Session& s, const uint8_t* data, size_t n, uint32_t now, size_t step = SIZE_MAX) {
  Event ev;
  for (size_t at = 0; at < n && ev.type == EventType::None;) {
    size_t used = 0;
    ev = s.feed(data + at, n - at < step ? n - at : step, used, now);
    if (!used) break;
    at += used;
  }
  return ev;
}

Event feedClear(Session& s, const char* body, uint32_t now) {
  uint8_t frame[700];
  const size_t n = clearFrame(bytes(body), strlen(body), frame, sizeof(frame));
  return feed(s, frame, n, now);
}

Event feedSealed(Session& s, const Way& way, uint8_t kind, uint64_t counter, const char* body, uint32_t now,
                 size_t step = SIZE_MAX) {
  static const uint8_t iv[16] = {1, 2, 3};
  const size_t n = sealFrame(way, kind, counter, iv, bytes(body), strlen(body), g_out, kBig);
  return feed(s, g_out, n, now, step);
}

// the PC's `ready`: the device writes no such body, so from its `proof`
void readyBody(const uint8_t proof[32], char* out, size_t cap) {
  char p[80] = {};
  proofBody(proof, p, sizeof(p));
  const char* from = strstr(p, "\"p\":");
  snprintf(out, cap, "{\"t\":\"ready\",%s", from ? from : "}");
}

struct Keys {
  uint8_t l[32];
  Derived d;
};

// a session on the first handshake set, up to `ready` accepted
const char* establish(Session& s, Fake& f, Keys& k, uint32_t now) {
  const HandshakeCase& c = kHandshake[0];
  unhex(c.L, k.l);
  unhex(c.nd, f.nd);
  NEED(derive(k.l, bytes(c.hello), strlen(c.hello), bytes(c.welcome), strlen(c.welcome), k.d));
  NEED(s.start(k.l, {&f, fakeRandom, fakeWrite}, now));
  NEED(feedClear(s, c.hello, now).type == EventType::None);
  f.n = 0;
  NEED(feedClear(s, c.ready, now).type == EventType::Ready);
  NEED(s.ready() && f.n == 0);
  return nullptr;
}

// ---- the vectors

const char* handshake(const HandshakeCase& c) {
  uint8_t l[32], np[16], nd[16], got[32];
  unhex(c.L, l);
  unhex(c.np, np);
  unhex(c.nd, nd);
  char body[128];
  NEED(welcomeBody(nd, body, sizeof(body)) && !strcmp(body, c.welcome));
  size_t n = clearFrame(bytes(body), strlen(body), g_out, kBig);
  NEED(is(g_out, n, c.welcomeFrame));
  Derived d;
  NEED(derive(l, bytes(c.hello), strlen(c.hello), bytes(c.welcome), strlen(c.welcome), d));
  NEED(is(d.ka, 32, c.ka));
  NEED(is(d.ks, 32, c.ks));
  NEED(is(d.devProof, 32, c.devProof));
  NEED(is(d.pcProof, 32, c.pcProof));
  NEED(is(d.pc.enc, 32, c.encPc));
  NEED(is(d.pc.mac, 32, c.macPc));
  NEED(is(d.dev.enc, 32, c.encDev));
  NEED(is(d.dev.mac, 32, c.macDev));
  NEED(proofBody(d.devProof, body, sizeof(body)) && !strcmp(body, c.proof));
  n = clearFrame(bytes(body), strlen(body), g_out, kBig);
  NEED(is(g_out, n, c.proofFrame));

  JsonDocument doc(psramAllocator());
  NEED(readNonceBody(bytes(c.hello), strlen(c.hello), "hello", "np", got, doc) == End::None);
  NEED(!memcmp(got, np, 16));
  NEED(readProofBody(bytes(c.ready), strlen(c.ready), "ready", got, doc) == End::None);
  NEED(!memcmp(got, d.pcProof, 32));

  // the same through a session, frame for frame, then a ping under its keys
  Fake f;
  memcpy(f.nd, nd, 16);
  Session s;
  NEED(s.start(l, {&f, fakeRandom, fakeWrite}, 0));
  n = unhex(c.helloFrame, g_frame);
  NEED(feed(s, g_frame, n, 0).type == EventType::None);
  const size_t wn = unhex(c.welcomeFrame, g_frame);
  const size_t pn = unhex(c.proofFrame, g_frame + wn);
  NEED(f.n == wn + pn && !memcmp(f.out, g_frame, f.n));
  n = unhex(c.readyFrame, g_frame);
  NEED(feed(s, g_frame, n, 0).type == EventType::Ready);
  f.n = 0;
  NEED(feedSealed(s, d.pc, kKindJson, 0, "{\"t\":\"ping\"}", 0).type == EventType::None);
  NEED(s.ready() && f.n > 4);
  size_t plain = 0;
  NEED(openFrame(d.dev, f.out + 4, f.n - 4, 0, g_out, kBig, plain) == End::None);
  NEED(plain == 12 && !memcmp(g_out, "{\"t\":\"pong\"}", 12));
  return nullptr;
}

const char* sealCase(const SealCase& c) {
  const Way w = wayOf(c.enc, c.mac);
  uint8_t iv[16];
  unhex(c.iv, iv);
  const size_t n = sealFrame(w, c.kind, c.counter, iv, bytes(c.body), strlen(c.body), g_out, kBig);
  NEED(is(g_out, n, c.frame));
  return nullptr;
}

const char* openCase(const OpenCase& c) {
  const size_t n = unhex(c.frame, g_frame);
  FrameReader r;
  r.setBuffer(g_reader, kPcJsonMax);
  size_t used = 0;
  End e = r.feed(g_frame, n, used, c.fromPc ? From::Pc : From::Device, c.ready);
  size_t plain = 0;
  if (e == End::None) {
    NEED(r.done() && used == n);
    const Way w = wayOf(c.enc, c.mac);
    e = openFrame(w, r.frame(), r.size(), c.counter, g_out, kBig, plain);
    JsonDocument doc(psramAllocator());
    if (e == End::None && r.frame()[0] == kKindJson && !parseBody(g_out, plain, doc)) e = End::Json;
  }
  if (c.ok) {
    NEED(e == End::None);
    NEED(plain == strlen(c.body) && !memcmp(g_out, c.body, plain));
  } else if (strcmp(endWord(e), c.end)) {
    return endWord(e);
  }
  return nullptr;
}

const char* headCase(const HeadCase& c) {
  const size_t n = unhex(c.head, g_frame);
  FrameReader r;
  r.setBuffer(g_reader, kPcJsonMax);
  size_t used = 0;
  const End e = r.feed(g_frame, n, used, c.fromPc ? From::Pc : From::Device, c.ready);
  if (c.ok) NEED(e == End::None && used == n);
  else if (strcmp(endWord(e), c.end)) return endWord(e);
  return nullptr;
}

const char* tamperCase(const TamperCase& c) {
  const HandshakeCase* set = nullptr;
  for (const HandshakeCase& h : kHandshake) {
    if (!strcmp(h.L, c.L) && !strcmp(h.np, c.np) && !strcmp(h.nd, c.nd)) set = &h;
  }
  NEED(set);
  char hello[128], welcome[128], ready[128];
  strlcpy(hello, set->hello, sizeof(hello));
  strlcpy(welcome, set->welcome, sizeof(welcome));
  char* part = c.hello ? hello : welcome;
  NEED(c.at < strlen(part));
  part[c.at] ^= c.flip;

  uint8_t l[32];
  unhex(c.L, l);
  Derived good, bad, pc;
  NEED(derive(l, bytes(set->hello), strlen(set->hello), bytes(set->welcome), strlen(set->welcome), good));
  NEED(derive(l, bytes(hello), strlen(hello), bytes(welcome), strlen(welcome), bad));
  NEED(memcmp(good.devProof, bad.devProof, 32));
  NEED(memcmp(good.pcProof, bad.pcProof, 32));

  // The device gets the changed hello; a changed welcome is what the PC got,
  // and its `ready` proves that one.
  NEED(derive(l, bytes(set->hello), strlen(set->hello), bytes(welcome), strlen(welcome), pc));
  Fake f;
  unhex(c.nd, f.nd);
  Session s;
  NEED(s.start(l, {&f, fakeRandom, fakeWrite}, 0));
  NEED(feedClear(s, hello, 0).type == EventType::None);
  readyBody(pc.pcProof, ready, sizeof(ready));
  const size_t sent = f.n;
  const Event ev = feedClear(s, ready, 0);
  NEED(ev.type == EventType::Ended && !strcmp(endWord(ev.why), c.end));
  NEED(f.n == sent);
  return nullptr;
}

const char* welcomeCase(const WelcomeCase& c) {
  JsonDocument doc(psramAllocator());
  uint8_t nd[16];
  const End e = readNonceBody(bytes(c.text), strlen(c.text), "welcome", "nd", nd, doc);
  if (c.ok) NEED(e == End::None && is(nd, 16, c.nd));
  else if (strcmp(endWord(e), c.end)) return endWord(e);
  return nullptr;
}

// ---- the Bluetooth packets (device-ble.json)

// the next word of a list of hex, decoded; false after the last. "-" is none.
bool word(const char*& list, uint8_t* out, size_t& n) {
  if (!*list) return false;
  for (n = 0; *list && *list != ' ';) {
    if (*list == '-') list++;
    else out[n++] = static_cast<uint8_t>(digit(list[0]) << 4 | digit(list[1])), list += 2;
  }
  if (*list) list++;
  return true;
}

const char* cutCase(const CutCase& c) {
  Cutter cutter;
  const char *frames = c.frames, *packets = c.packets;
  size_t n, want;
  uint8_t packet[kRoomMax];
  while (word(frames, g_frame, n)) {
    for (size_t at = 0; at < n;) {
      const size_t size = cutter.next(g_frame, n, at, packet, c.room);
      NEED(word(packets, g_out, want));
      NEED(size == want && !memcmp(packet, g_out, size));
    }
  }
  NEED(!*packets);
  return nullptr;
}

const char* joinCase(const JoinCase& c) {
  Joiner joiner;
  const char* packets = c.packets;
  const char* end = "";
  size_t n, got = 0;
  while (word(packets, g_frame, n)) {
    if (!joiner.take(g_frame, n)) {
      end = endWord(End::Packet);
      break;
    }
    memcpy(g_out + got, g_frame + 1, n - 1);
    got += n - 1;
  }
  NEED(is(g_out, got, c.bytes));
  NEED(!strcmp(end, c.end));
  return nullptr;
}

// the twin of dump() in vectors_to_c.py
void dumpSnap(const Snapshot& s, char* out, size_t cap) {
  size_t at = 0;
  auto add = [&](const char* format, auto... v) {
    if (at < cap) at += snprintf(out + at, cap - at, format, v...);
  };
  const Counts& c = s.counts;
  add("snap %lld %d %s %s %d\n", (long long)s.at, (int)s.stale, s.mood, s.watcher, (int)s.more);
  add("counts %d %d %d %d %d %d %d %d\n", (int)c.waiting, (int)c.busy, (int)c.idle, (int)c.running, (int)c.queued,
      (int)c.needsInput, (int)c.cutOff, (int)c.unread);
  for (int i = 0; i < s.usageCount; i++) {
    const Usage& u = s.usage[i];
    add("usage %s %d %lld %lld %lld %d\n", u.provider, (int)u.old, (long long)u.asof, (long long)u.expReset,
        (long long)u.expLen, u.back);
    for (int k = 0; k < u.windowCount; k++) {
      const UsageWindow& w = u.windows[k];
      add("w %s|%d|%lld|%s|%d\n", w.label, (int)w.pct, (long long)w.reset, w.sev, (int)w.limited);
    }
  }
  for (int i = 0; i < s.rowCount; i++) {
    const Row& r = s.rows[i];
    add("row %s|%s|%s|%s|%s|%s|%lld|%d|%d|%s|%s|%lld|%lld|%d\n", r.key, r.kind, r.status, r.title, r.project, r.detail,
        (long long)r.since, (int)r.unread, (int)r.acts, r.sign, r.mark, (long long)r.clockFrom, (long long)r.clockTo, (int)r.quiet);
  }
  if (s.hasAsk) {
    add("ask %d %lld %s\n", (int)s.ask.count, (long long)s.ask.deadline, s.ask.say);
    for (int i = 0; i < s.ask.titleCount; i++) add("title %s\n", s.ask.titles[i]);
  }
  for (int i = 0; i < s.reloadCount; i++) {
    const Reload& r = s.reloads[i];
    add("reload %s|%s|%s|%s|%lld\n", r.key, r.text, r.state, r.window, (long long)r.seen);
  }
  for (int i = 0; i < s.noteCount; i++) {
    const Note& n = s.notes[i];
    add("note %s|%s|%s|%s|%d|%d\n", n.word, n.text, n.tone, n.fig, (int)n.lit, (int)n.red);
  }
}

const char* snapCase(const SnapCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(parseBody(bytes(c.json), strlen(c.json), doc));
  JsonObjectConst msg = doc.as<JsonObjectConst>();
  NEED(msgType(msg) == Msg::Snap);
  readSnap(msg, *g_snap);
  dumpSnap(*g_snap, g_dump, kText);
  if (!strcmp(g_dump, c.dump)) return nullptr;
  // name the first line that differs
  static char why[120];
  size_t i = 0, line = 0;
  while (g_dump[i] && g_dump[i] == c.dump[i]) {
    if (g_dump[i++] == '\n') line = i;
  }
  snprintf(why, sizeof(why), "got '%.*s'", (int)strcspn(g_dump + line, "\n"), g_dump + line);
  return why;
}

const char* actCase(const ActCase& c) {
  char out[1024];
  NEED(writeAct({c.n, c.verb, c.key, c.arg}, out, sizeof(out)));
  NEED(!strcmp(out, c.json));
  return nullptr;
}

const char* ackCase(const AckCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(parseBody(bytes(c.json), strlen(c.json), doc));
  JsonObjectConst msg = doc.as<JsonObjectConst>();
  NEED(msgType(msg) == Msg::Ack);
  Ack a;
  NEED(readAck(msg, a));
  NEED(a.n == c.n && a.ok == c.ok && !strcmp(a.say, c.say));
  return nullptr;
}

// ---- the lines and the question menu (device-talk.json)

Say* g_say;
Talk* g_talk;

bool isMsg(const char* json, Msg want, JsonDocument& doc) {
  return parseBody(bytes(json), strlen(json), doc) && msgType(doc.as<JsonObjectConst>()) == want;
}

// the twins of the dumps in talk() of vectors_to_c.py
const char* sayCase(const SayCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(isMsg(c.json, Msg::Say, doc));
  const Say& s = *g_say;
  NEED(readSay(doc.as<JsonObjectConst>(), *g_say));
  size_t at = snprintf(g_dump, kText, "say %lld %d %d %s %s %s\n", (long long)s.id, (int)s.holdMs, (int)s.endMs,
                       s.mood, s.pri, s.name);
  for (int i = 0; i < s.boxCount; i++) at += snprintf(g_dump + at, kText - at, "box %s\n", s.box[i]);
  NEED(!strcmp(g_dump, c.dump));
  return nullptr;
}

const char* talkCase(const TalkCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(isMsg(c.json, Msg::Talk, doc));
  const Talk& t = *g_talk;
  NEED(readTalk(doc.as<JsonObjectConst>(), *g_talk));
  size_t at = snprintf(g_dump, kText, "talk %lld %d %s %s|%s\n", (long long)t.n, t.lit, t.mood, t.name, t.text);
  for (int i = 0; i < t.rowCount; i++) {
    at += snprintf(g_dump + at, kText - at, "row %d %s\n", (int)t.rows[i].main, t.rows[i].text);
  }
  NEED(!strcmp(g_dump, c.dump));
  return nullptr;
}

const char* sayEndCase(const SayEndCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(isMsg(c.json, Msg::SayEnd, doc));
  int64_t id = 0;
  NEED(readSayEnd(doc.as<JsonObjectConst>(), id) && id == c.id);
  return nullptr;
}

const char* talkEndCase(const TalkEndCase& c) {
  JsonDocument doc(psramAllocator());
  NEED(isMsg(c.json, Msg::TalkEnd, doc));
  return nullptr;
}

const char* saidCase(const SaidCase& c) {
  char out[96];
  NEED(writeSaid(c.id, c.how, out, sizeof(out)));
  NEED(!strcmp(out, c.json));
  return nullptr;
}

const char* talkOutCase(const TalkOutCase& c) {
  char out[96];
  NEED(writeTalk(c.what, c.n, c.row, out, sizeof(out)));
  NEED(!strcmp(out, c.json));
  return nullptr;
}

// refused whole, and cut at the device's own caps
const char* talkCaps() {
  JsonDocument doc(psramAllocator());
  auto read = [&](const char* json) { return !deserializeJson(doc, json); };
  NEED(read("{\"t\":\"say\",\"id\":1,\"endMs\":9,\"boxes\":[]}"));
  NEED(!readSay(doc.as<JsonObjectConst>(), *g_say));
  NEED(read("{\"t\":\"say\",\"id\":1,\"endMs\":9,\"boxes\":[\"a\",2]}"));
  NEED(!readSay(doc.as<JsonObjectConst>(), *g_say));
  NEED(read("{\"t\":\"talk\",\"n\":1,\"text\":\"\",\"rows\":[{\"main\":true}]}"));
  NEED(!readTalk(doc.as<JsonObjectConst>(), *g_talk));
  NEED(read("{\"t\":\"say\",\"id\":1,\"endMs\":9,\"boxes\":[]}"));
  for (int i = 0; i <= kBoxes; i++) doc["boxes"].add("b");
  NEED(readSay(doc.as<JsonObjectConst>(), *g_say) && g_say->boxCount == kBoxes);
  return nullptr;
}

// ---- the session's ends (spec 6.2, 6.3)

const char* unpaired() {
  Fake f;
  Session s;
  NEED(s.start(nullptr, {&f, fakeRandom, fakeWrite}, 0));
  const Event ev = feedClear(s, kHandshake[0].hello, 0);
  NEED(ev.type == EventType::Ended && ev.why == End::Unpaired && f.n == 0);
  return nullptr;
}

const char* wrongKey() {
  uint8_t l[32] = {7};
  Fake f;
  unhex(kHandshake[0].nd, f.nd);
  Session s;
  NEED(s.start(l, {&f, fakeRandom, fakeWrite}, 0));
  NEED(feedClear(s, kHandshake[0].hello, 0).type == EventType::None);
  const size_t sent = f.n;
  const Event ev = feedClear(s, kHandshake[0].ready, 0);
  NEED(ev.type == EventType::Ended && ev.why == End::Proof && f.n == sent);
  return nullptr;
}

const char* deadline() {
  uint8_t l[32] = {};
  Fake f;
  Session s;
  NEED(s.start(l, {&f, fakeRandom, fakeWrite}, 1000));
  NEED(s.tick(1000 + kDeadlineMs - 1) == End::None);
  NEED(s.tick(1000 + kDeadlineMs) == End::Deadline);
  return nullptr;
}

const char* stall() {
  uint8_t l[32] = {};
  Fake f;
  Session s;
  NEED(s.start(l, {&f, fakeRandom, fakeWrite}, 0));
  const uint8_t half[3] = {20, 0, 0};
  NEED(feed(s, half, sizeof(half), 0).type == EventType::None);
  NEED(s.tick(kStallMs - 1) == End::None);
  NEED(s.tick(kStallMs) == End::Stall);
  return nullptr;
}

const char* silence() {
  Fake f;
  Keys k;
  Session s;
  // across the wrap of millis()
  const uint32_t now = 0xFFFFF000u;
  if (const char* why = establish(s, f, k, now)) return why;
  NEED(s.tick(now + kSilenceMs) == End::None);
  // not inside a frame, which the stall rule has
  const uint8_t half[3] = {20, 0, 0};
  NEED(feed(s, half, sizeof(half), now + kSilenceMs).type == EventType::None);
  NEED(s.tick(now + kSilenceMs + 1) == End::None);
  Session t;
  Fake g;
  if (const char* why = establish(t, g, k, now)) return why;
  NEED(t.tick(now + kSilenceMs + 1) == End::Silence);
  return nullptr;
}

const char* messages() {
  Fake f;
  Keys k;
  Session s;
  if (const char* why = establish(s, f, k, 0)) return why;

  Event ev = feedSealed(s, k.d.pc, kKindJson, 0, "{\"t\":\"time\",\"utc\":1765843200000,\"tz\":-540}", 0, 1);
  Time t;
  NEED(ev.type == EventType::Message && msgType(ev.msg) == Msg::Time);
  NEED(readTime(ev.msg, t) && t.utc == 1765843200000LL && t.tz == -540);

  ev = feedSealed(s, k.d.pc, kKindJson, 1, "{\"t\":\"cfg\",\"rest\":0,\"skin\":\"ink-2\",\"host\":\"DESK\"}", 0);
  Cfg c;
  NEED(ev.type == EventType::Message && msgType(ev.msg) == Msg::Cfg);
  readCfg(ev.msg, c);
  NEED(c.rest == 0 && !strcmp(c.skin, "ink-2") && !strcmp(c.host, "DESK"));

  ev = feedSealed(s, k.d.pc, kKindJson, 2, "{\"t\":\"later\",\"x\":[1]}", 0);
  NEED(ev.type == EventType::Message && msgType(ev.msg) == Msg::Unknown && s.ready());

  // the device's frames count from 0, each one more
  for (uint64_t i = 0; i < 2; i++) {
    f.n = 0;
    NEED(s.send("{\"t\":\"pong\"}", 12) && f.n > 4);
    size_t n = 0;
    NEED(openFrame(k.d.dev, f.out + 4, f.n - 4, i, g_out, kBig, n) == End::None && n == 12);
  }

  ev = feedSealed(s, k.d.pc, kKindJson, 3, "{\"t\":\"bye\",\"why\":\"forgotten\"}", 0);
  NEED(ev.type == EventType::Ended && ev.why == End::Bye && !strcmp(s.byeWhy(), "forgotten"));
  NEED(!s.ready() && !s.send("{\"t\":\"pong\"}", 12));
  return nullptr;
}

// one sealed frame on a fresh session ends it with `want`
const char* ends(uint8_t kind, uint64_t counter, const char* body, End want) {
  Fake f;
  Keys k;
  Session s;
  if (const char* why = establish(s, f, k, 0)) return why;
  const Event ev = feedSealed(s, k.d.pc, kind, counter, body, 0);
  NEED(ev.type == EventType::Ended);
  return ev.why == want && f.n == 0 ? nullptr : endWord(ev.why);
}

const char* clearAfterReady() {
  Fake f;
  Keys k;
  Session s;
  if (const char* why = establish(s, f, k, 0)) return why;
  const Event ev = feedClear(s, kHandshake[0].hello, 0);
  NEED(ev.type == EventType::Ended && ev.why == End::Kind);
  return nullptr;
}

const char* badText() {
  JsonDocument doc(psramAllocator());
  NEED(!parseBody(bytes("{\"t\":\"\xC0\xAF\"}"), 10, doc));
  NEED(!parseBody(bytes("{\"t\":\"a\"}{}"), 11, doc));
  NEED(parseBody(bytes(" {\"t\":\"a\"}\r\n"), 12, doc));
  return nullptr;
}

// an overlay before `w`: only an error is kept, as ERROR
const char* oldNotes() {
  const char* json =
      "{\"t\":\"snap\",\"notes\":[{\"t\":\"usage: 5h 91%\",\"tone\":\"warn\"},{\"t\":\"broken\",\"tone\":\"error\"}]}";
  JsonDocument doc(psramAllocator());
  NEED(parseBody(bytes(json), strlen(json), doc));
  readSnap(doc.as<JsonObjectConst>(), *g_snap);
  NEED(g_snap->noteCount == 1);
  NEED(!strcmp(g_snap->notes[0].word, "ERROR") && !strcmp(g_snap->notes[0].text, "broken"));
  return nullptr;
}

// an overlay before `back` and `say`
const char* oldUsage() {
  const char* json = "{\"t\":\"snap\",\"usage\":[{\"p\":\"claude\",\"w\":[]}],\"ask\":{\"keys\":[\"a\"],\"count\":2}}";
  JsonDocument doc(psramAllocator());
  NEED(parseBody(bytes(json), strlen(json), doc));
  readSnap(doc.as<JsonObjectConst>(), *g_snap);
  NEED(g_snap->usage[0].back == -1);
  NEED(g_snap->ask.count == 2 && !*g_snap->ask.say);
  return nullptr;
}

const char* statCase() {
  const Pack packs[] = {{"default", "9f2c0a7e41b3d5c8"}};
  const Stat s{"abcdefghij", "0.1.0", "panel", 1,  "192.168.0.31", 17301504, packs, 1,
               "",           1,       -1,      200000, 61, "joined"};
  char out[512];
  const size_t n = writeStat(s, out, sizeof(out));
  NEED(n && n == strlen(out));
  NEED(!strcmp(out,
               "{\"t\":\"stat\",\"id\":\"abcdefghij\",\"fw\":\"0.1.0\",\"ui\":\"panel\",\"proto\":1,\"ip\":\"192.168.0.31\","
               "\"free\":17301504,\"packs\":[{\"id\":\"default\",\"src\":\"9f2c0a7e41b3d5c8\"}],\"font\":\"\","
               "\"rssi\":null,\"battery\":null,\"heap\":200000,\"up\":61,\"wifi\":\"joined\"}"));
  NEED(!writeStat(s, out, 40));
  return nullptr;
}

// ---- the pack reader (device-pack.json)

struct Bytes {
  const uint8_t* at;
  size_t n;
};

bool readBytes(void* ctx, uint32_t at, uint8_t* out, size_t n) {
  const Bytes& b = *static_cast<const Bytes*>(ctx);
  if (at > b.n || n > b.n - at) return false;
  memcpy(out, b.at + at, n);
  return true;
}

bool loadHex(skin::Pack& pack, const char* hex) {
  Bytes b{g_frame, unhex(hex, g_frame)};
  return pack.load({&b, readBytes, static_cast<uint32_t>(b.n)});
}

const char* moodWord(skin::Mood m) { return m == skin::Mood::None ? "-" : skin::kMoodIds[static_cast<int>(m)]; }

// the twin of pack_dump() in vectors_to_c.py
void dumpPack(const skin::Pack& p, char* out, size_t cap) {
  size_t at = 0;
  auto add = [&](const char* format, auto... v) {
    if (at < cap) at += snprintf(out + at, cap - at, format, v...);
  };
  add("pack %s %s %06x\n", p.id(), p.src(), (unsigned)p.box());
  for (int i = 0; i < skin::kMoods; i++) {
    const skin::Clip& c = p.clip(static_cast<skin::Mood>(i));
    if (c.frames) {
      add("mood %s %u %u %u %d\n", skin::kMoodIds[i], (unsigned)c.first, (unsigned)c.frames, (unsigned)c.fps,
          (int)c.pingpong);
    }
  }
  const skin::Clip& s = p.swap();
  if (s.frames) add("swap %u %u %u\n", (unsigned)s.first, (unsigned)s.frames, (unsigned)s.fps);
  for (uint32_t i = 0; i < p.count(); i++) add("frame %u %u\n", (unsigned)p.frame(i).at, (unsigned)p.frame(i).size);
  for (int i = 0; i < skin::kMoods; i++) {
    add("face %s %s\n", skin::kMoodIds[i], moodWord(p.face(static_cast<skin::Mood>(i))));
  }
}

const char* goodPackCase(const GoodPackCase& c) {
  skin::Pack p;
  NEED(loadHex(p, c.pack));
  dumpPack(p, g_dump, kText);
  NEED(!strcmp(g_dump, c.dump));
  return nullptr;
}

const char* badPackCase(const BadPackCase& c) {
  skin::Pack p;
  NEED(!loadHex(p, c.pack));
  NEED(!p.loaded() && !p.count());
  return nullptr;
}

const char* faceCase(const FaceCase& c) {
  skin::Pack p;
  NEED(loadHex(p, c.pack));
  NEED(!strcmp(moodWord(p.face(skin::moodOf(c.want))), c.face));
  return nullptr;
}

const char* frameAtCase(const FrameAtCase& c) {
  NEED(skin::frameAt(c.pingpong, c.frames, c.step) == c.frame);
  return nullptr;
}

// ---- the cards and their answers

Cards* g_cards;

bool readCardsText(const char* json) {
  JsonDocument doc(psramAllocator());
  return !deserializeJson(doc, json) && msgType(doc.as<JsonObjectConst>()) == Msg::Cards &&
         readCards(doc.as<JsonObjectConst>(), *g_cards);
}

const char* answerCase(const AnswerCase& c) {
  NEED(readCardsText(c.cards));
  uint8_t akey[32];
  Entropy e = {};
  unhex(c.akey, akey);
  unhex(c.mid, e.mid);
  unhex(c.iv, e.iv);
  unhex(c.nonce, e.nonce);
  static char raw[kRawSize], body[kRawSize + 256];
  const PermitCard& p = g_cards->permit[0];
  const AskCard& a = g_cards->ask[0];
  NEED(c.permit ? g_cards->permitCount == 1 : g_cards->askCount == 1);
  NEED(c.permit ? answerPermit(akey, p, c.allow, e, c.ts, raw, sizeof(raw))
                : answerAsk(akey, a, c.picks, e, c.ts, raw, sizeof(raw)));
  NEED(!strcmp(raw, c.raw));
  const Ans ans = {c.n, c.permit ? "permit" : "ask", c.permit ? p.rid : a.rid, c.permit ? p.job : "",
                   c.permit ? (c.allow ? "permit" : "refuse") : "", raw};
  NEED(writeAns(ans, body, sizeof(body)));
  NEED(!strcmp(body, c.ans));
  return nullptr;
}

// the device's own caps, and what is dropped whole
const char* cardCaps() {
  JsonDocument doc(psramAllocator());
  doc["t"] = "cards";
  JsonArray permits = doc["permit"].to<JsonArray>();
  doc["ask"].to<JsonArray>();
  const int64_t untils[] = {500, 100, 400, 200, 300};
  for (int64_t until : untils) {
    JsonObject m = permits.add<JsonObject>();
    m["rid"] = "r";
    m["job"] = "j";
    m["aid"] = "a";
    m["h"] = "h";
    m["tool"] = "Bash";
    m["what"] = "ls";
    m["until"] = until;
    m["btn"] = true;
  }
  permits.add<JsonObject>()["rid"] = "no-more";  // malformed: not counted
  doc["more"] = 9;  // the device counts its own
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards));
  NEED(g_cards->permitCount == kPermits);
  NEED(g_cards->permit[0].until == 100 && g_cards->permit[1].until == 200 && g_cards->permit[2].until == 300);
  NEED(g_cards->more == 2);
  NEED(!g_cards->permit[0].part);
  NEED(!readCardsText("{\"t\":\"cards\",\"permit\":[]}"));

  NEED(readCardsText("{\"t\":\"cards\",\"permit\":[],\"ask\":[{\"rid\":\"r\",\"qh\":\"h\",\"sid8\":\"s\","
                     "\"until\":1,\"btn\":true,\"q\":[{\"text\":\"a\",\"o\":[]},{\"text\":\"b\",\"o\":[]},"
                     "{\"text\":\"c\",\"o\":[]},{\"text\":\"d\",\"o\":[]},{\"text\":\"e\",\"o\":[]}]}]}"));
  NEED(g_cards->askCount == 1 && g_cards->ask[0].count == kQuestions && !g_cards->ask[0].btn);
  NEED(!g_cards->ask[0].key[0]);  // a PC that sends no `k`

  // what the link sends whole is whole here; a tool name cut anywhere is said
  char text[121];
  memset(text, 'a', sizeof(text));
  text[120] = 0;
  doc.clear();
  doc["t"] = "cards";
  doc["ask"].to<JsonArray>();
  JsonObject p = doc["permit"].to<JsonArray>().add<JsonObject>();
  p["rid"] = "r";
  p["job"] = "j";
  p["aid"] = "a";
  p["h"] = "h";
  p["what"] = "{}";
  p["until"] = 1;
  p["tool"] = text + 56;  // 64
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && !g_cards->permit[0].part);
  p["tool"] = text + 55;
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && g_cards->permit[0].part);
  p["tool"] = "mcp__server__tr\xE2\x80\xA6";
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && g_cards->permit[0].part);
  NEED(!*g_cards->permit[0].risk);  // no key: nothing to say
  p["risk"] = "dfio";
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && !strcmp(g_cards->permit[0].risk, "dfio"));

  doc["permit"].to<JsonArray>();
  JsonObject a = doc["ask"].to<JsonArray>().add<JsonObject>();
  a["rid"] = "r";
  a["qh"] = "h";
  a["sid8"] = "s";
  a["until"] = 1;
  JsonObject q = a["q"].to<JsonArray>().add<JsonObject>();
  q["head"] = text + 60;  // 60
  q["text"] = "t";
  q["o"].to<JsonArray>().add<JsonObject>()["l"] = text;  // 120
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards));
  NEED(strlen(g_cards->ask[0].q[0].head) == 60 && strlen(g_cards->ask[0].q[0].o[0].label) == 120);
  a["k"] = "s:1";
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && !strcmp(g_cards->ask[0].key, "s:1"));
  NEED(!g_cards->ask[0].at);  // nor when it was asked
  a["at"] = 1797413400000LL;
  NEED(readCards(doc.as<JsonObjectConst>(), *g_cards) && g_cards->ask[0].at == 1797413400000LL);
  return nullptr;
}

// a card says how far back its talk goes; one from an older PC says nothing
const char* cardOld() {
  auto* c = static_cast<Card*>(psAlloc(sizeof(Card)));
  if (!c) return "no memory";
  JsonDocument doc(psramAllocator());
  doc["k"] = "s:1";
  JsonArray turns = doc["turns"].to<JsonArray>();
  for (int i = 0; i < kTurns + 5; i++) turns.add<JsonObject>()["t"] = i;
  bool ok = readCard(doc.as<JsonObjectConst>(), *c) && c->turnCount == kTurns && !*c->old && !c->pages;
  doc["old"]["n"] = 2;
  doc["old"]["s"] = "start";
  ok = ok && readCard(doc.as<JsonObjectConst>(), *c) && c->pages == 2 && !strcmp(c->old, "start");
  ok = ok && !c->ask.count && !c->ask.why[0];  // a PC that sends no `ask`
  JsonObject ask = doc["ask"].to<JsonObject>();
  ask["why"] = "Answer it in the terminal.";
  JsonObject q = ask["q"].to<JsonArray>().add<JsonObject>();
  q["text"] = "Go on?";
  q["o"].to<JsonArray>().add<JsonObject>()["l"] = "Yes";
  ok = ok && readCard(doc.as<JsonObjectConst>(), *c) && c->ask.count == 1 && c->ask.q[0].optionCount == 1 &&
       !strcmp(c->ask.why, "Answer it in the terminal.") && !c->ask.at;
  ask["at"] = 1797413400000LL;
  ok = ok && readCard(doc.as<JsonObjectConst>(), *c) && c->ask.at == 1797413400000LL;
  free(c);
  return ok ? nullptr : "the card's old or ask";
}

// ---- the rounds over the kept networks (sys/rounds.h)

const char* roundOne() {
  using rounds::Met;
  using rounds::Next;
  rounds::Rounds r;
  r.start(1);
  // one not found is passed at once, and says so
  Next next = r.failed(Met::NoNetwork);
  NEED(next == Next::Over && r.at == 0 && r.shows(next, Met::NoNetwork) == Met::NoNetwork);
  // refused twice says so, once does not
  r.start(1);
  Met met = r.refusal();
  NEED(met == Met::Nothing);
  next = r.failed(met);
  NEED(next == Next::Again && r.shows(next, met) == Met::Nothing);
  met = r.refusal();
  next = r.failed(met);
  NEED(next == Next::Over && r.shows(next, met) == Met::WrongPassword);
  // no address is said at once
  next = r.failed(Met::NoAddress);
  NEED(next == Next::Again && r.shows(next, Met::NoAddress) == Met::NoAddress);
  return nullptr;
}

const char* roundThree() {
  using rounds::Met;
  using rounds::Next;
  rounds::Rounds r;
  r.start(3);
  // missing ones are passed at once, any other gets a second try
  Next next = r.failed(Met::NoNetwork);
  NEED(next == Next::Pass && r.at == 1 && r.shows(next, Met::NoNetwork) == Met::Nothing);
  next = r.failed(Met::NoAddress);
  NEED(next == Next::Again && r.at == 1 && r.shows(next, Met::NoAddress) == Met::Nothing);
  next = r.failed(Met::NoAddress);
  NEED(next == Next::Pass && r.at == 2);
  // the end says the worst met, and the next round begins from the front
  next = r.failed(Met::NoNetwork);
  NEED(next == Next::Over && r.at == 0 && r.shows(next, Met::NoNetwork) == Met::NoAddress);
  NEED(r.failed(Met::NoNetwork) == Next::Pass && r.worst == Met::NoNetwork);
  // after a lost join it starts at the joined one and wraps
  r.joined(2);
  NEED(r.count == 3 && r.at == 2);
  NEED(r.failed(Met::NoNetwork) == Next::Pass && r.at == 0);
  NEED(r.failed(Met::NoNetwork) == Next::Pass && r.at == 1);
  NEED(r.failed(Met::NoNetwork) == Next::Over && r.at == 0);
  return nullptr;
}

const char* roundFirstDrop() {
  NEED(rounds::dropWait(rounds::kPassMs, true) == rounds::kCoreTryMs);
  NEED(rounds::dropWait(rounds::kPassMs, false) == rounds::kPassMs);
  NEED(rounds::dropWait(6000, true) == 6000);
  return nullptr;
}

// ---- what a phone on the board's hotspot sends (sys/portal.h)

portal::Got rd(const std::string& s, portal::Request& r) { return portal::read(s.c_str(), s.size(), r); }

const char* portalRequest() {
  using namespace portal;
  Request r;
  NEED(rd("GET / HTTP/1.1\r\nHost: 203.0.113.1\r\n\r\n", r) == Got::Whole && !r.post && !strcmp(r.path, "/") &&
       !strcmp(r.host, "203.0.113.1") && r.size == 0);
  NEED(rd("GET / HTTP/1.1\r\nHost: 203.0.113.1\r\n", r) == Got::More);
  NEED(rd("GET /generate_204?x=1 HTTP/1.1\r\nhost: connectivitycheck.gstatic.com\r\n\r\n", r) == Got::Whole &&
       !strcmp(r.path, "/generate_204") && strcmp(r.host, "203.0.113.1"));
  NEED(rd("GET /nets HTTP/1.1\r\nUser-Agent: Host: no\r\nHOST:203.0.113.1:80\r\n\r\n", r) == Got::Whole &&
       !strcmp(r.host, "203.0.113.1"));
  NEED(rd("GET / HTTP/1.1\r\n\r\n", r) == Got::Whole && !*r.host);
  const std::string head = "POST /join HTTP/1.1\r\nHost: 203.0.113.1\r\nContent-Length: 7\r\n\r\n";
  NEED(rd(head + "{\"a\":1", r) == Got::More);
  NEED(rd(head + "{\"a\":1}", r) == Got::Whole && r.post && r.size == 7 && !strncmp(r.body, "{\"a\":1}", 7));
  NEED(rd("POST /join HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n", r) == Got::Bad);
  NEED(rd("POST /join HTTP/1.1\r\nContent-Length: 2048\r\n\r\n", r) == Got::Bad);
  NEED(rd("PUT / HTTP/1.1\r\n\r\n", r) == Got::Bad);
  NEED(rd("GET http://x/ HTTP/1.1\r\n\r\n", r) == Got::Bad);
  NEED(rd("\r\n\r\n", r) == Got::Bad);
  const std::string far = "GET /" + std::string(100, 'a') + " HTTP/1.1\r\nHost: " + std::string(100, 'b') + "\r\n\r\n";
  NEED(rd(far, r) == Got::Whole && !*r.path && !*r.host);
  NEED(rd(std::string(kRequestMost, 'a'), r) == Got::Bad);
  return nullptr;
}

const char* portalName() {
  using portal::dns;
  const uint8_t ip[4] = {203, 0, 113, 1};
  uint8_t q[] = {0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, 'a', 2, 'b', 'c', 0, 0, 1, 0, 1};
  uint8_t out[272];
  size_t n = dns(q, sizeof(q), ip, out, sizeof(out));
  NEED(n == sizeof(q) + 16 && out[0] == 0x12 && out[1] == 0x34 && out[2] == 0x85 && out[3] == 0 && out[5] == 1 &&
       out[7] == 1 && !memcmp(out + n - 4, ip, 4) && out[sizeof(q)] == 0xC0);
  q[19] = 28;  // AAAA
  n = dns(q, sizeof(q), ip, out, sizeof(out));
  NEED(n == sizeof(q) && out[7] == 0 && out[3] == 0);
  q[19] = 1;
  for (size_t cut = 0; cut < sizeof(q); cut++) NEED(dns(q, cut, ip, out, sizeof(out)) == 0);
  q[2] = 0x81;  // an answer
  NEED(dns(q, sizeof(q), ip, out, sizeof(out)) == 0);
  q[2] = 1, q[12] = 0xC0;  // a pointer
  NEED(dns(q, sizeof(q), ip, out, sizeof(out)) == 0);
  q[12] = 63;  // past the end
  NEED(dns(q, sizeof(q), ip, out, sizeof(out)) == 0);
  q[12] = 1;
  NEED(dns(q, sizeof(q), ip, out, 30) == 0);
  return nullptr;
}

// ---- the pace of a usage window (ui/pace.h), the cases of the PC's pace.rs

const char* paceCases() {
  constexpr int64_t T = 1760000000000LL, H = 3600000, M = 60000, D = 24 * H;
  using pace::Level;
  auto five = [](int pct, int64_t reset, int64_t at) { return pace::of("5h", pct, false, reset, at, T); };
  NEED(five(60, T + 3 * H, T).out == T + 80 * M);
  NEED(!five(20, T + 3 * H, T).out && !five(5, T + 3 * H, T).out && !five(60, T + 290 * M, T).out);
  NEED(!pace::of("5h", 60, true, T + 3 * H, T, T).out && !five(100, T + 3 * H, T).out);
  NEED(five(60, T - M, T - H).level == Level::None);
  // one already past is not said, the level stays
  NEED(five(60, T + 3 * H, T - H).level == Level::Critical && !five(60, T + 3 * H, T - H).out);
  NEED(pace::of("WEEK", 75, false, T + 3 * D, T, T).out == T + 32 * H);
  NEED(!pace::of("Opus week", 25, false, T + 3 * D, T, T).out);
  // half the window gone: it lands at twice the percent
  auto half = [&](int pct) { return five(pct, T + pace::kFiveMs / 2, T); };
  NEED(half(44).level == Level::None && half(45).level == Level::Warning && half(50).level == Level::Warning);
  NEED(half(51).level == Level::Critical && half(50).over == 0 && fabsf(half(60).over - 0.2f) < 1e-5f);
  // no known length, the reset further off than the window, no time
  NEED(pace::of("month", 60, false, T + D, T, T).level == Level::None);
  NEED(five(60, T + pace::kFiveMs + 1, T).level == Level::None && five(60, 0, T).level == Level::None);
  NEED(pace::of("5h", 60, false, T + 3 * H, T, 0).level == Level::None);
  return nullptr;
}

const char* paceRush() {
  constexpr int64_t T = 1760000000000LL, H = 3600000;
  static Usage u;
  u = {};
  u.asof = T;
  u.windowCount = 1;
  UsageWindow& w = u.windows[0];
  strlcpy(w.label, "5h", sizeof(w.label));
  strlcpy(w.sev, "normal", sizeof(w.sev));
  w.reset = T + 3 * H;
  auto at = [&](int pct) { w.pct = pct; return pace::rush(u, w, T); };
  NEED(at(38) == 0 && fabsf(at(50) - 0.25f) < 1e-5f && fabsf(at(44) - 0.10f) < 1e-5f);
  NEED(fabsf(at(41) - pace::kRushMin) < 1e-5f);  // barely over
  NEED(fabsf(at(80) - 0.2f) < 1e-5f);            // no more than is left
  w.pct = 50;
  NEED(pace::tone(u, w, T) == pace::Level::Critical);
  u.old = true;
  NEED(pace::rush(u, w, T) == 0 && pace::tone(u, w, T) == pace::Level::None);
  return nullptr;
}

template <typename T, size_t N>
void run(const T (&cases)[N], const char* (*one)(const T&)) {
  for (const T& c : cases) result(c.name, one(c));
}

// cases with no name of their own
template <typename T, size_t N>
void run(const T (&cases)[N], const char* name, const char* (*one)(const T&)) {
  for (const T& c : cases) result(name, one(c));
}

void runAll() {
  g_frame = static_cast<uint8_t*>(psAlloc(kBig));
  g_out = static_cast<uint8_t*>(psAlloc(kBig));
  g_reader = static_cast<uint8_t*>(psAlloc(kPcJsonMax));
  g_dump = static_cast<char*>(psAlloc(kText));
  g_snap = static_cast<Snapshot*>(psAlloc(sizeof(Snapshot)));
  g_cards = static_cast<Cards*>(psAlloc(sizeof(Cards)));
  g_say = static_cast<Say*>(psAlloc(sizeof(Say)));
  g_talk = static_cast<Talk*>(psAlloc(sizeof(Talk)));
  if (!g_frame || !g_out || !g_reader || !g_dump || !g_snap || !g_cards || !g_say || !g_talk) {
    result("setup", "no PSRAM");
    return;
  }
  run(kHandshake, handshake);
  run(kSeal, sealCase);
  run(kOpen, openCase);
  run(kHead, headCase);
  run(kTamper, tamperCase);
  run(kWelcome, welcomeCase);
  run(kCut, cutCase);
  run(kJoin, joinCase);
  run(kSnap, snapCase);
  run(kAct, actCase);
  run(kAck, ackCase);
  run(kGoodPack, goodPackCase);
  run(kBadPack, badPackCase);
  run(kFace, faceCase);
  run(kFrameAt, frameAtCase);
  run(kAnswer, answerCase);
  result("cards: caps and malformed", cardCaps());
  run(kSay, "say", sayCase);
  run(kSayEnd, "say-end", sayEndCase);
  run(kTalk, "talk", talkCase);
  run(kTalkEnd, "talk-end", talkEndCase);
  run(kSaid, "said", saidCase);
  run(kTalkOut, "talk out", talkOutCase);
  result("talk: caps and malformed", talkCaps());

  result("end: unpaired closes after hello", unpaired());
  result("end: a wrong key", wrongKey());
  result("end: no ready in 3 s", deadline());
  result("end: a stalled frame", stall());
  result("end: 15 s of silence", silence());
  result("session: time, cfg, unknown t, send, bye", messages());
  result("end: a skipped counter", ends(kKindJson, 1, "{\"t\":\"ping\"}", End::Counter));
  result("end: a file frame with no transfer", ends(kKindFile, 0, "bytes", End::Kind));
  result("end: a body that is no object", ends(kKindJson, 0, "[1]", End::Json));
  result("end: a clear frame after ready", clearAfterReady());
  result("body: bad UTF-8 and trailing text", badText());
  result("snap: notes with no word", oldNotes());
  result("snap: usage and an ask from before back and say", oldUsage());
  result("card: how far back it goes", cardOld());
  result("write: stat", statCase());
  result("rounds: one network", roundOne());
  result("rounds: three networks", roundThree());
  result("rounds: the first drop's wait", roundFirstDrop());
  result("portal: a request", portalRequest());
  result("portal: a name", portalName());
  result("pace: as the PC's", paceCases());
  result("pace: the yellow", paceRush());
}

}  // namespace

void setup() {
  Serial.begin(115200);
  runAll();
}

void loop() {
  for (int i = 0; i < g_failed && i < kKept; i++) Serial.println(g_lines[i]);
  if (g_failed > kKept) Serial.printf("... and %d more failed\n", g_failed - kKept);
  Serial.printf("vectors: %d passed, %d failed\n", g_passed, g_failed);
  delay(5000);
}
