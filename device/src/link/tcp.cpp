#include "tcp.h"

#include <ESPmDNS.h>
#include <errno.h>
#include <esp_random.h>
#include <esp_task_wdt.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/semphr.h>
#include <freertos/task.h>
#include <lwip/sockets.h>

#include <atomic>

#include "../skin/store.h"
#include "../sys/guard.h"
#include "../sys/hotspot.h"
#include "../sys/log.h"
#include "../sys/nvs.h"
#include "../sys/trace.h"
#include "../sys/ota.h"
#include "../sys/wifi.h"
#include "ble.h"
#include "cable.h"  // the firmware's version and protocol number
#include "mem.h"
#include "packets.h"
#include "session.h"

namespace cqlink {
namespace tcp {

namespace {

constexpr int kWaiting = 2;            // the waiting room
constexpr int kSockets = kWaiting + 1;  // and the proven one
constexpr int kBle = kSockets;          // the Bluetooth connection's slot
constexpr int kSlots = kSockets + 1;
constexpr uint32_t kKeepMs = 1000;     // a waiting one this young is not pushed out
constexpr uint32_t kStatMs = 60000;
constexpr uint32_t kSelectMs = 50;     // how late a deadline or a change is seen
constexpr uint32_t kBleSelectMs = 10;  // with Bluetooth up, whose bytes wake no select
constexpr uint32_t kAloneMs = 30000;   // no session for this long: Bluetooth too
constexpr uint32_t kBleAgainMs = 30000;  // after a start that failed
constexpr uint32_t kSendMs = 2000;
constexpr uint32_t kStack = 8192;
constexpr size_t kStatSize = 2048;     // 16 packs are 1.1 KB of it
constexpr int kActs = 4;              // taps waiting to be sent
constexpr int kEvs = 4;               // events the loop task has not taken
constexpr int kWords = 8;             // `said`s and `talk`s waiting to be sent
constexpr int32_t kRestMinutes = 10;  // before any `cfg`

struct Slot {
  int fd = -1;
  bool ble = false;  // open over Bluetooth, with no fd
  Joiner joiner;
  bool open() const { return fd >= 0 || ble; }
  uint32_t at = 0;   // accepted
  uint32_t seq = 0;  // which came later
  Session session;
};

// a tap on its way from the loop task; "" is left out
struct Queued {
  char verb[kWordSize];
  char key[kKeySize];
  char arg[33];  // a skin's id is the longest
};

Slot g_slots[kSlots];
int g_proven = -1;
int g_listen = -1;
uint32_t g_seq = 0;
uint32_t g_statAt = 0;
// A `snap` is parsed into the scratch one, the link task's own, and copied into
// g_snap under the lock: the loop task never sees a half one.
Snapshot* g_scratch = nullptr;
Snapshot* g_snap = nullptr;
Card* g_cardScratch = nullptr;  // as g_scratch and g_snap are
Card* g_card = nullptr;
bool g_haveCard = false;     // with what follows, under the lock
uint32_t g_cards = 0;
Cfg* g_cfg = nullptr;
bool g_haveCfg = false;
Ev* g_evs = nullptr;
int g_evCount = 0;
char* g_statBody = nullptr;  // PSRAM
Queued g_acts[kActs];  // under the lock
int g_actCount = 0;    // under the lock
uint32_t g_actN = 0;   // the last `act`'s or `ans`'s n in this session, under the lock

// an answer on its way from the loop task; n 0 is none
struct Sealed {
  uint32_t n;
  char kind[8];
  char rid[kIdSize];
  char job[kJobSize];
  char act[8];
  char raw[kRawSize];
};
Sealed g_ans{};          // under the lock
uint32_t g_ansN = 0;     // the last answer's n, under the lock
// a `said` or a `talk` on its way from the loop task
struct Word {
  const char* how;   // a `said`'s; null: a `talk`
  const char* what;  // a `talk`'s `do`
  int64_t n;         // a `said`'s id, or a `talk`'s n
  int row;
};
Word g_words[kWords];  // under the lock
int g_wordCount = 0;   // under the lock
Say* g_sayScratch = nullptr;  // as g_scratch and g_snap are
Say* g_say = nullptr;
bool g_haveSay = false;  // under the lock
Talk* g_talkScratch = nullptr;
Talk* g_talk = nullptr;
bool g_haveTalk = false;  // under the lock
Cards* g_cardsScratch = nullptr;  // as g_scratch and g_snap are
Cards* g_shownCards = nullptr;
bool g_haveCards = false;  // under the lock
char g_name[12] = {};  // the mDNS name in use
char g_called[12] = {};  // the Bluetooth one, "" while not paired
uint32_t g_alone = 0;    // since when there is no session
uint32_t g_bleTried = 0;
std::atomic<bool> g_noWifi{false};  // the dev build's `wifi 0`
std::atomic<bool> g_wifiAsked{false};
std::atomic<bool> g_carrierAsked{false};
std::atomic<bool> g_hotspot{false};

SemaphoreHandle_t g_lock = nullptr;
View g_view{};
std::atomic<bool> g_changed{true};  // true: the first pass reads the settings
std::atomic<int> g_battery{-1};
std::atomic<uint32_t> g_fsFree{0};
std::atomic<const char*> g_lastEnd{"none"};
std::atomic<int> g_waitingCount{0};
std::atomic<bool> g_isProven{false};
TaskHandle_t g_task = nullptr;

// under the lock: what one session said is not the next one's
void forgetSaid() {
  g_view.haveSnap = false;
  g_view.stale = false;
  g_haveCard = false;
  g_haveCfg = false;
  g_evCount = 0;
  g_view.timed = false;
  g_view.ackN = 0;
  g_ans.n = g_ansN = 0;
  g_wordCount = 0;
  g_haveSay = g_haveTalk = false;
  g_view.says++;
  g_view.talks++;
  if (g_haveCards) {  // card text does not outlive its session
    memset(g_shownCards, 0, sizeof(Cards));
    g_haveCards = false;
    g_view.cards++;
  }
}

struct Locked {
  Locked() { xSemaphoreTake(g_lock, portMAX_DELAY); }
  ~Locked() { xSemaphoreGive(g_lock); }
};

void randomBytes(void*, uint8_t* out, size_t n) { esp_fill_random(out, n); }

// all of it, or false; SO_SNDTIMEO bounds a peer that stops reading
bool writeAll(void* ctx, const uint8_t* data, size_t n) {
  if (static_cast<Slot*>(ctx)->ble) return ble::send(data, n);
  const int fd = static_cast<Slot*>(ctx)->fd;
  while (n) {
    const int w = lwip_send(fd, data, n, 0);
    if (w <= 0) return false;
    data += w;
    n -= w;
  }
  return true;
}

void count() {
  int waiting = 0;
  for (int i = 0; i < kSlots; i++) waiting += g_slots[i].open() && i != g_proven;
  g_waitingCount = waiting;
  g_isProven = g_proven >= 0;
}

// Close a slot; the proven one takes what it showed with it (spec 6.3).
void drop(int i) {
  Slot& s = g_slots[i];
  if (!s.open()) return;
  s.session.end(End::Closed);  // the first reason stays
  const bool forgotten = !strcmp(s.session.byeWhy(), "forgotten");
  g_lastEnd = endWord(s.session.ended());
  // before the forget is told: the PC waits for the close
  if (s.ble) ble::close();
  else lwip_close(s.fd);
  s.ble = false;
  s.fd = -1;
  if (i == g_proven) {
    g_proven = -1;
    g_alone = millis();
    dlog::line("link: session over, %s", g_lastEnd.load());
    skin::store::drop();  // a transfer under way goes with its session
    ota::drop();
    g_fsFree = skin::store::freeBytes();
    Locked l;
    g_view.up = false;
    forgetSaid();
    g_actCount = 0;
    if (forgotten) g_view.forgets++;
  }
}

void sendStat() {
  store::Config c;
  store::get(c);
  char ip[16];
  wlan::ip(ip, sizeof(ip));
  Stat s{};
  s.id = c.id;
  s.fw = cable::kFwVersion;
  s.ui = cable::kUi;
  s.proto = cable::kProto;
  s.ip = ip;
  s.freeBytes = g_fsFree;
  Pack packs[skin::store::kMost];
  s.packs = packs;
  s.packCount = skin::store::list(packs, skin::store::kMost);
  s.font = "";
  s.rssi = wlan::rssi();
  s.battery = g_battery;
  s.heap = ESP.getFreeHeap();
  s.up = static_cast<uint32_t>(esp_timer_get_time() / 1000000);
  s.wifi = wlan::word(wlan::state());
  const size_t n = writeStat(s, g_statBody, kStatSize);
  wipe(&c, sizeof(c));
  g_statAt = millis();
  if (n && g_proven >= 0) g_slots[g_proven].session.send(g_statBody, n);
}

// a pack stored or deleted: the PC hears of it at once
void storeChanged() {
  g_fsFree = skin::store::freeBytes();
  sendStat();
}

void onOffer(JsonObjectConst msg) {
  Offer o;
  if (!readOffer(msg, o)) return;
  Session& s = g_slots[g_proven].session;
  char body[96];
  size_t n;
  const bool firmware = !strcmp(o.name, "firmware");
  const char* why = ota::open() || (firmware && skin::store::receiving()) ? "busy"
                    : firmware                                           ? ota::offer(o)
                                                                         : skin::store::offer(o.name, o.size, o.sha256);
  if (firmware && !*why) return;  // the tap answers: installAnswered()
  if (*why) {
    n = writeFileOk(o.n, why, body, sizeof(body));  // one already open stays open
  } else {
    s.fileOpen(true);
    n = writeFileGo(o.n, body, sizeof(body));
  }
  s.send(body, n);
}

// Install, Not now or neither: what the PC waits for since its offer.
void installAnswered() {
  const char* why;
  if (g_proven < 0 || !ota::answered(why)) return;
  Session& s = g_slots[g_proven].session;
  if (!*why) s.fileOpen(true);
  char body[96];
  s.send(body, *why ? writeFileOk(ota::number(), why, body, sizeof(body)) : writeFileGo(ota::number(), body, sizeof(body)));
}

void onFileEnd(int64_t n) {
  if (ota::receiving()) {
    Session& s = g_slots[g_proven].session;
    s.fileOpen(false);
    esp_task_wdt_reset();  // the whole image is read back
    const char* why = ota::finish();
    esp_task_wdt_reset();
    char body[96];
    s.send(body, writeFileOk(n, why, body, sizeof(body)));
    ota::told();
    return;
  }
  if (!skin::store::receiving()) return;
  Session& s = g_slots[g_proven].session;
  s.fileOpen(false);
  esp_task_wdt_reset();  // the last write, the rename and a walk of the file system
  const char* why = skin::store::finish();
  esp_task_wdt_reset();
  char body[96];
  s.send(body, writeFileOk(n, why, body, sizeof(body)));
  storeChanged();
}

// The queued taps, each under the next n. The lock is not held while sending:
// a send can block for kSendMs.
void sendActs() {
  static Queued q;
  static char body[512];
  while (g_proven >= 0) {
    {
      Locked l;
      if (!g_actCount) return;
      q = g_acts[0];
      memmove(g_acts, g_acts + 1, --g_actCount * sizeof(Queued));
    }
    uint32_t seq;
    {
      Locked l;
      seq = ++g_actN;
    }
    const Act a{seq, q.verb, q.key, q.arg};
    const size_t n = writeAct(a, body, sizeof(body));
    if (n) g_slots[g_proven].session.send(body, n);
  }
}

void sendAnswer() {
  static Sealed a;
  static char body[kRawSize + 256];
  if (g_proven < 0) return;
  {
    Locked l;
    if (!g_ans.n) return;
    a = g_ans;
    g_ans.n = 0;
  }
  const size_t n = writeAns({a.n, a.kind, a.rid, a.job, a.act, a.raw}, body, sizeof(body));
  if (n) g_slots[g_proven].session.send(body, n);
  wipe(&a, sizeof(a));
  wipe(body, sizeof(body));
}

void sendWords() {
  static char body[96];
  while (g_proven >= 0) {
    Word w;
    {
      Locked l;
      if (!g_wordCount) return;
      w = g_words[0];
      memmove(g_words, g_words + 1, --g_wordCount * sizeof(Word));
    }
    const size_t n = w.how ? writeSaid(w.n, w.how, body, sizeof(body)) : writeTalk(w.what, w.n, w.row, body, sizeof(body));
    if (n) g_slots[g_proven].session.send(body, n);
  }
}

bool queue(const Word& w) {
  if (!g_lock) return false;
  Locked l;
  if (!g_view.up || g_wordCount == kWords) return false;
  g_words[g_wordCount++] = w;
  return true;
}

// Slot `i` proved itself: it replaces an older proven one only.
void onReady(int i) {
  if (g_proven >= 0) {
    if (g_slots[g_proven].seq > g_slots[i].seq) {
      g_slots[i].session.end(End::Closed);
      return;
    }
    drop(g_proven);
  }
  g_proven = i;
  {
    Locked l;
    g_actN = 0;
    g_view.up = !g_changed;  // not one that changed() has already disowned
    g_view.ble = g_slots[i].ble;
    forgetSaid();
  }
  dlog::line("link: session up%s", g_slots[i].ble ? " over Bluetooth" : "");
  sendStat();
  // the last crash, until the PC says it has it
  const char* crash = guard::report();
  if (*crash) g_slots[i].session.send(crash, strlen(crash));
}

// What the loop task is to see is kept under the lock, the last of each, with a
// number that moves. A malformed message is let go by, as is an `ack` that
// took its act: the next `snap` shows what came of it.
void onMessage(JsonObjectConst msg) {
  switch (msgType(msg)) {
    case Msg::Snap: {
      readSnap(msg, *g_scratch);
      groupRows(*g_scratch);  // before the lock, which is held for the copy only
      Locked l;
      if (g_changed) break;  // not from a session that changed() has already disowned
      memcpy(g_snap, g_scratch, sizeof(Snapshot));
      g_view.haveSnap = true;
      g_view.stale = g_snap->stale;
      g_view.counts = g_snap->counts;
      g_view.snaps++;
      break;
    }
    case Msg::Time: {
      Time t;
      if (!readTime(msg, t)) break;
      // the log's stamps are since the start: once a run, what they stand for
      if (static bool said = false; !said) {
        said = true;
        dlog::line("clock: %lld s after 1970, UTC", static_cast<long long>(t.utc / 1000));
      }
      Locked l;
      g_view.haveTime = true;
      g_view.utcMs = t.utc;
      g_view.tz = t.tz;
      g_view.atUs = esp_timer_get_time();
      g_view.timed = !g_changed;
      break;
    }
    case Msg::Cfg: {
      static Cfg c;  // this task's alone, and over 1 KB
      readCfg(msg, c);
      Locked l;
      // not from a session that changed() has already disowned
      if (g_changed) break;
      strlcpy(g_view.host, c.host, sizeof(g_view.host));
      strlcpy(g_view.skin, c.skin, sizeof(g_view.skin));
      g_view.rest = c.rest;
      if (c.hasLook) g_view.hasLook = true, g_view.look = c.look;
      *g_cfg = c;
      g_haveCfg = true;
      break;
    }
    case Msg::Card: {
      if (!readCard(msg, *g_cardScratch)) break;
      Locked l;
      if (g_changed) break;
      memcpy(g_card, g_cardScratch, sizeof(Card));
      g_haveCard = true;
      g_cards++;
      break;
    }
    case Msg::Cards: {
      if (!readCards(msg, *g_cardsScratch)) break;
      {
        Locked l;
        if (!g_changed) {
          memcpy(g_shownCards, g_cardsScratch, sizeof(Cards));
          g_haveCards = true;
          g_view.cards++;
        }
      }
      memset(g_cardsScratch, 0, sizeof(Cards));
      break;
    }
    case Msg::Ev: {
      static Ev e;  // this task's alone
      if (!readEv(msg, e)) break;
      Locked l;
      if (g_changed) break;
      if (g_evCount == kEvs) memmove(g_evs, g_evs + 1, --g_evCount * sizeof(Ev));
      g_evs[g_evCount++] = e;
      break;
    }
    case Msg::Say: {
      if (!readSay(msg, *g_sayScratch)) break;
      Locked l;
      if (g_changed) break;
      memcpy(g_say, g_sayScratch, sizeof(Say));
      g_haveSay = true;
      g_view.sayMs = millis();
      g_view.says++;
      break;
    }
    case Msg::SayEnd: {
      int64_t id;
      if (!readSayEnd(msg, id)) break;
      Locked l;
      if (!g_haveSay || g_say->id != id) break;  // of a line another has taken the place of
      g_haveSay = false;
      g_view.says++;
      break;
    }
    case Msg::Talk: {
      if (!readTalk(msg, *g_talkScratch)) break;
      Locked l;
      if (g_changed) break;
      memcpy(g_talk, g_talkScratch, sizeof(Talk));
      g_haveTalk = true;
      g_view.talks++;
      break;
    }
    case Msg::TalkEnd: {
      Locked l;
      g_haveTalk = false;
      g_view.talks++;
      break;
    }
    case Msg::Ack: {
      Ack a;
      if (!readAck(msg, a)) break;
      Locked l;
      if (g_ansN && a.n == static_cast<int64_t>(g_ansN)) {  // said on its card
        g_view.ackN = g_ansN;
        g_view.ackOk = a.ok;
        strlcpy(g_view.ackSay, a.say, sizeof(g_view.ackSay));
        break;
      }
      if (a.ok) break;
      g_view.refusals++;
      strlcpy(g_view.refusal, a.say, sizeof(g_view.refusal));
      break;
    }
    // `msg` is gone once anything is sent: each reads it first
    case Msg::File:
      onOffer(msg);
      break;
    case Msg::FileEnd:
      onFileEnd(msg["n"].as<int64_t>());
      break;
    case Msg::CrashOk:
      guard::reported();
      break;
    case Msg::Rm:
      skin::store::remove(msg["name"] | "");
      storeChanged();
      break;
    default:
      break;
  }
}

// what a connection sent, to its session
void take(int i, const uint8_t* buf, size_t n) {
  Slot& s = g_slots[i];
  size_t at = 0;
  while (at < n && s.session.ended() == End::None) {
    size_t used = 0;
    const Event e = s.session.feed(buf + at, n - at, used, millis());
    at += used;
    if (e.type == EventType::Ready) onReady(i);
    else if (e.type == EventType::Message && i == g_proven) onMessage(e.msg);
    // past the offered size: the session ends (spec 6.4)
    else if (e.type == EventType::File &&
             !(ota::receiving() ? ota::data(e.data, e.size) : skin::store::data(e.data, e.size))) {
      s.session.end(End::Limit);
    }
  }
}

void readSlot(int i) {
  Slot& s = g_slots[i];
  static uint8_t buf[1436];  // a TCP segment
  const int n = lwip_recv(s.fd, buf, sizeof(buf), MSG_DONTWAIT);
  if (n == 0 || (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK)) {
    s.session.end(End::Closed);
    return;
  }
  if (n > 0) take(i, buf, n);
}

// The slot's session begins, under the key there is.
void startSlot(int i) {
  Slot& s = g_slots[i];
  s.at = millis();
  s.seq = ++g_seq;
  store::Config c;
  store::get(c);
  const Hooks hooks{&s, randomBytes, writeAll};
  if (!s.session.start(c.paired() ? c.key : nullptr, hooks, s.at)) drop(i);
  wipe(&c, sizeof(c));
}

// Bluetooth: up only while WiFi does not reach the PC, since it takes 42 KB of
// internal RAM and WiFi's quick answers. A session over WiFi ends it.
void tendBle() {
  if (ble::up()) {
    if (g_proven < 0 || g_proven == kBle) return;
    const trace::Took took("ble stop");
    drop(kBle);
    ble::stop();
    dlog::line("ble: off, WiFi has the PC");
    return;
  }
  if (!*g_called || g_proven >= 0 || store::num(store::Num::Carrier) == store::kWifi) return;
  const uint32_t now = millis();
  if (wlan::state() != wlan::State::None && now - g_alone < kAloneMs) return;
  if (g_bleTried && now - g_bleTried < kBleAgainMs) return;
  const bool first = !g_bleTried;
  g_bleTried = now | 1;
  const trace::Took took("ble start");
  if (ble::start(g_called)) dlog::line("ble: on");
  else if (first) dlog::line("ble: did not start, %u bytes free", static_cast<unsigned>(heap_caps_get_free_size(MALLOC_CAP_INTERNAL)));
}

void readBle() {
  const uint8_t* data;
  size_t n;
  for (ble::What w; (w = ble::poll(data, n)) != ble::What::None;) {
    Slot& s = g_slots[kBle];
    switch (w) {
      case ble::What::Opened:
        s.ble = true;
        s.joiner = Joiner();
        startSlot(kBle);
        break;
      case ble::What::Packet:
        if (!s.ble) break;
        if (s.joiner.take(data, n)) take(kBle, data + 1, n - 1);
        else s.session.end(End::Packet);
        if (s.session.ended() != End::None) drop(kBle);
        break;
      default:
        drop(kBle);
    }
  }
}

void acceptOne() {
  const int fd = lwip_accept(g_listen, nullptr, nullptr);
  if (fd < 0) return;
  const uint32_t now = millis();
  int free = -1, oldest = -1, waiting = 0;
  for (int i = 0; i < kSockets; i++) {
    if (g_slots[i].fd < 0) {
      free = i;
    } else if (i != g_proven) {
      waiting++;
      if (oldest < 0 || g_slots[i].seq < g_slots[oldest].seq) oldest = i;
    }
  }
  if (waiting >= kWaiting) {
    if (now - g_slots[oldest].at < kKeepMs) {
      lwip_close(fd);
      return;
    }
    drop(oldest);
    free = oldest;
  }
  int on = 1;
  lwip_setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof(on));
  timeval tv{kSendMs / 1000, 0};
  lwip_setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
  g_slots[free].fd = fd;
  startSlot(free);
}

bool listenOn() {
  g_listen = lwip_socket(AF_INET, SOCK_STREAM, 0);
  if (g_listen < 0) return false;
  int on = 1;
  lwip_setsockopt(g_listen, SOL_SOCKET, SO_REUSEADDR, &on, sizeof(on));
  sockaddr_in a{};
  a.sin_family = AF_INET;
  a.sin_addr.s_addr = htonl(INADDR_ANY);
  a.sin_port = htons(kPort);
  if (lwip_bind(g_listen, reinterpret_cast<sockaddr*>(&a), sizeof(a)) < 0 || lwip_listen(g_listen, kWaiting) < 0) {
    lwip_close(g_listen);
    g_listen = -1;
    return false;
  }
  lwip_fcntl(g_listen, F_SETFL, O_NONBLOCK);
  return true;
}

// chatq-<id5>, or no name while not paired
void announce(const store::Config& c) {
  char name[sizeof(g_name)] = {};
  if (c.paired()) snprintf(name, sizeof(name), "chatq-%.5s", c.id);
  strlcpy(g_called, name, sizeof(g_called));
  if (!strcmp(name, g_name)) return;
  if (g_name[0]) MDNS.end();
  g_name[0] = 0;
  if (name[0] && MDNS.begin(name)) strlcpy(g_name, name, sizeof(g_name));
}

bool noAir() { return g_noWifi || store::num(store::Num::Carrier) == store::kBle; }

// `wifi 0` and `wifi 1`: as if the network went and came, sessions left alone
void switchWifi() {
  store::Net nets[store::kNets];
  const int n = store::nets(nets);
  wlan::use(nets, noAir() ? 0 : n);
  wipe(nets, sizeof(nets));
}

void readSettings() {
  for (int i = 0; i < kSlots; i++) drop(i);
  ble::stop();  // its name may be another now
  g_alone = millis();
  g_bleTried = 0;
  store::Config c;
  store::get(c);
  announce(c);
  wipe(&c, sizeof(c));
  switchWifi();
}

// a session on the one that is ruled out ends, and the other need not wait
void switchCarrier() {
  const int way = store::num(store::Num::Carrier);
  if (way == store::kBle) {
    for (int i = 0; i < kSockets; i++) drop(i);
  } else if (way == store::kWifi && ble::up()) {
    drop(kBle);
    ble::stop();
  }
  g_bleTried = 0;
  switchWifi();
}

// The hotspot has the radio to itself: no session, no Bluetooth, no network.
void openHotspot() {
  for (int i = 0; i < kSlots; i++) drop(i);
  ble::stop();
  wlan::use(nullptr, 0);
  spot::open();
}

void task(void*) {
  esp_task_wdt_add(nullptr);
  listenOn();
  for (;;) {
    esp_task_wdt_reset();
    if (g_hotspot != spot::on()) {
      if (g_hotspot) {
        openHotspot();
      } else {
        spot::close();
        g_changed = true;
      }
    }
    if (spot::on()) {
      wlan::poll();
      spot::poll();
      count();
      continue;
    }
    if (g_changed.exchange(false)) readSettings();
    if (g_wifiAsked.exchange(false)) switchWifi();
    if (g_carrierAsked.exchange(false)) switchCarrier();
    wlan::poll();

    fd_set set;
    FD_ZERO(&set);
    int top = -1;
    auto watch = [&](int fd) {
      if (fd < 0) return;
      FD_SET(fd, &set);
      if (fd > top) top = fd;
    };
    watch(g_listen);
    for (const Slot& s : g_slots) watch(s.fd);
    const uint32_t wait = ble::up() ? kBleSelectMs : kSelectMs;
    timeval tv{0, static_cast<long>(wait * 1000)};
    const int got = top < 0 ? 0 : lwip_select(top + 1, &set, nullptr, nullptr, &tv);
    if (top < 0 || got < 0) vTaskDelay(pdMS_TO_TICKS(wait));

    if (got > 0) {
      for (int i = 0; i < kSlots; i++) {
        if (g_slots[i].fd >= 0 && FD_ISSET(g_slots[i].fd, &set)) readSlot(i);
      }
      // last: a new connection must not take a slot whose bit is still unread
      if (g_listen >= 0 && FD_ISSET(g_listen, &set)) acceptOne();
    }
    readBle();

    // the deadline, the stall rule and the silence rule
    for (int i = 0; i < kSlots; i++) {
      if (g_slots[i].open() && g_slots[i].session.tick(millis()) != End::None) drop(i);
    }
    if (g_proven >= 0 && millis() - g_statAt >= kStatMs) sendStat();
    installAnswered();
    sendActs();
    sendAnswer();
    sendWords();
    tendBle();
    count();
  }
}

}  // namespace

void begin(uint32_t fsFree) {
  g_fsFree = fsFree;
  g_view.rest = kRestMinutes;
  g_lock = xSemaphoreCreateMutex();
  g_scratch = static_cast<Snapshot*>(psAlloc(sizeof(Snapshot)));
  g_snap = static_cast<Snapshot*>(psAlloc(sizeof(Snapshot)));
  g_statBody = static_cast<char*>(psAlloc(kStatSize));
  g_cardScratch = static_cast<Card*>(psAlloc(sizeof(Card)));
  g_card = static_cast<Card*>(psAlloc(sizeof(Card)));
  g_cfg = static_cast<Cfg*>(psAlloc(sizeof(Cfg)));
  g_evs = static_cast<Ev*>(psAlloc(kEvs * sizeof(Ev)));
  g_cardsScratch = static_cast<Cards*>(psAlloc(sizeof(Cards)));
  g_shownCards = static_cast<Cards*>(psAlloc(sizeof(Cards)));
  g_sayScratch = static_cast<Say*>(psAlloc(sizeof(Say)));
  g_say = static_cast<Say*>(psAlloc(sizeof(Say)));
  g_talkScratch = static_cast<Talk*>(psAlloc(sizeof(Talk)));
  g_talk = static_cast<Talk*>(psAlloc(sizeof(Talk)));
  if (!g_lock || !g_scratch || !g_snap || !g_cardScratch || !g_card || !g_cfg || !g_evs || !g_statBody ||
      !g_cardsScratch || !g_shownCards || !g_sayScratch || !g_say || !g_talkScratch || !g_talk) {
    Serial.println("link: no memory, not started");
    return;
  }
  // core 0: on core 1 it would take turns with the loop task, which draws, at every message
  if (xTaskCreatePinnedToCore(task, "link", kStack, nullptr, 1, &g_task, 0) != pdPASS) Serial.println("link: the task did not start");
}

void view(View& out) {
  if (!g_lock) {
    out = View{};
    out.rest = kRestMinutes;
    out.receiving = -1;
    return;
  }
  Locked l;
  out = g_view;
  out.receiving = ota::percent() >= 0 ? ota::percent() : skin::store::percent();
}

bool snapshot(Snapshot& out, uint32_t& seq) {
  if (!g_lock) return false;
  Locked l;
  if (!g_view.haveSnap) return false;
  memcpy(&out, g_snap, sizeof(Snapshot));
  seq = g_view.snaps;
  return true;
}

bool config(Cfg& out) {
  if (!g_lock) return false;
  Locked l;
  if (!g_haveCfg) return false;
  out = *g_cfg;
  return true;
}

bool card(Card& out, uint32_t& seq) {
  if (!g_lock) return false;
  Locked l;
  if (!g_haveCard) return false;
  memcpy(&out, g_card, sizeof(Card));
  seq = g_cards;
  return true;
}

bool cards(Cards& out, uint32_t& seq) {
  if (!g_lock) return false;
  Locked l;
  if (!g_haveCards) return false;
  memcpy(&out, g_shownCards, sizeof(Cards));
  seq = g_view.cards;
  return true;
}

bool line(Say& out) {
  if (!g_lock) return false;
  Locked l;
  if (!g_haveSay) return false;
  memcpy(&out, g_say, sizeof(Say));
  return true;
}

bool menu(Talk& out) {
  if (!g_lock) return false;
  Locked l;
  if (!g_haveTalk) return false;
  memcpy(&out, g_talk, sizeof(Talk));
  return true;
}

bool said(int64_t id, const char* how) { return queue({how, nullptr, id, -1}); }
bool talk(const char* what, int64_t n, int row) { return queue({nullptr, what, n, row}); }

uint32_t answer(const char* kind, const char* rid, const char* job, const char* act, const char* raw) {
  if (!g_lock || strlen(raw) >= sizeof(Sealed::raw)) return 0;
  Locked l;
  if (!g_view.up || g_ans.n) return 0;
  g_ans.n = g_ansN = ++g_actN;
  strlcpy(g_ans.kind, kind, sizeof(g_ans.kind));
  strlcpy(g_ans.rid, rid, sizeof(g_ans.rid));
  strlcpy(g_ans.job, job, sizeof(g_ans.job));
  strlcpy(g_ans.act, act, sizeof(g_ans.act));
  strlcpy(g_ans.raw, raw, sizeof(g_ans.raw));
  return g_ans.n;
}

bool takeEv(Ev& out) {
  if (!g_lock) return false;
  Locked l;
  if (!g_evCount) return false;
  out = g_evs[0];
  memmove(g_evs, g_evs + 1, --g_evCount * sizeof(Ev));
  return true;
}

bool act(const char* verb, const char* key, const char* arg) {
  if (!key) key = "";
  if (!arg) arg = "";
  // refused rather than cut: a cut one would name something else, or nothing
  if (!g_lock || !verb || !*verb || strlen(verb) >= sizeof(Queued::verb) || strlen(key) >= sizeof(Queued::key) ||
      strlen(arg) >= sizeof(Queued::arg)) {
    return false;
  }
  Locked l;
  if (!g_view.up || g_actCount == kActs) return false;
  Queued& q = g_acts[g_actCount++];
  strlcpy(q.verb, verb, sizeof(q.verb));
  strlcpy(q.key, key, sizeof(q.key));
  strlcpy(q.arg, arg, sizeof(q.arg));
  return true;
}

// The old session's view stops counting here, not at the task's next pass: the
// loop task looks again before that and would save the old PC's name as the
// new one's.
void changed() {
  if (!g_lock) return;  // no task to tell
  Locked l;
  g_view.up = false;
  forgetSaid();
  g_view.host[0] = 0;
  g_view.skin[0] = 0;
  g_actCount = 0;
  g_changed = true;
}
void carrier() { g_carrierAsked = true; }
void hotspot(bool on) { g_hotspot = on; }
void noWifi(bool on) {
  g_noWifi = on;
  g_wifiAsked = true;
}
void setBattery(int percent) { g_battery = percent; }
void setFsFree(uint32_t bytes) { g_fsFree = bytes; }

Info info() {
  Info i{};
  i.listening = g_listen >= 0;
  i.proven = g_isProven;
  i.ble = ble::word();
  i.waiting = g_waitingCount;
  i.lastEnd = g_lastEnd;
  i.stackFree = g_task ? uxTaskGetStackHighWaterMark(g_task) : 0;
  return i;
}

}  // namespace tcp
}  // namespace cqlink
