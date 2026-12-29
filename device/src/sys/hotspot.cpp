#include "hotspot.h"

#include <ArduinoJson.h>
#include <WiFi.h>
#include <errno.h>
#include <esp_heap_caps.h>
#include <esp_random.h>
#include <freertos/semphr.h>
#include <lwip/sockets.h>

#include <atomic>

#include "../link/mem.h"
#include "../link/seal.h"
#include "../link/snap.h"
#include "hotspot_font.h"
#include "hotspot_page.h"
#include "log.h"
#include "portal.h"

namespace spot {

const char kUrl[] = "http://203.0.113.1/";

namespace {

constexpr int kPhones = 4;         // connections at once: a phone opens several
constexpr int kSeen = 20;          // the networks listed, the strongest first
constexpr uint32_t kSendMs = 2000;
constexpr uint32_t kIdleMs = 5000;  // a connection that asks nothing
constexpr uint32_t kScanMs = 8000;
constexpr int kLooks = 6;
constexpr uint32_t kLookAgainMs = 500;
constexpr uint32_t kTryMs = 45000;  // two tries of wifi.cpp and what lies between
constexpr uint32_t kBeforeMs = 400;  // the page has its answer before the channel moves
constexpr size_t kOutMost = 3072;
// Not a private address: Android 12 and later opens no page of a hotspot whose
// names lead to one (esp-idf issue 19354). This range is kept for documents
// (RFC 5737), so no network and no site has it.
const IPAddress kIp(203, 0, 113, 1);
constexpr const char* kHost = "203.0.113.1";

struct Phone {
  int fd = -1;
  uint32_t at = 0;
  size_t n = 0;
  char* text = nullptr;  // PSRAM
};

struct Seen {
  char ssid[33];
  int8_t rssi;
  uint8_t channel;
  bool locked;
};

SemaphoreHandle_t g_lock = nullptr;
View g_view{};         // under the lock
store::Net g_joined{};  // under the lock, until take()
store::Net g_try{};
uint32_t g_tryAt = 0;
bool g_trying = false;  // wlan has it
bool g_handed = false;  // it joined, and take() has it
bool g_scanning = false, g_looked = false;
bool g_blind = false;  // the last look came to nothing
std::atomic<int> g_saved{-1};  // saved()'s word, -1 before it
int g_looks = 0;
uint32_t g_scanAt = 0;
Seen* g_seen = nullptr;  // PSRAM
int g_seenN = 0;
char* g_out = nullptr;   // PSRAM
int g_web = -1, g_names = -1;
Phone g_phones[kPhones];

struct Locked {
  Locked() { xSemaphoreTake(g_lock, portMAX_DELAY); }
  ~Locked() { xSemaphoreGive(g_lock); }
};

Step step() { return g_view.step; }  // this task is the only one that writes it

void enter(Step s) {
  Locked l;
  g_view.step = s;
}

// The internal RAM the radio lives on, in the log at each step.
void note(const char* at) {
  const unsigned free = heap_caps_get_free_size(MALLOC_CAP_DMA), most = heap_caps_get_largest_free_block(MALLOC_CAP_DMA),
                 least = heap_caps_get_minimum_free_size(MALLOC_CAP_DMA);
  dlog::line("hotspot: %s, internal RAM free %u, largest piece %u, least ever %u", at, free, most, least);
}

// n letters of 32 that are not taken for each other, five random bits each
void word(char* out, int n) {
  constexpr char kLetters[] = "abcdefghijkmnpqrstuvwxyz23456789";
  static_assert(sizeof(kLetters) == 33);
  while (n--) *out++ = kLetters[esp_random() & 31];
  *out = 0;
}

// ---- the networks around

void look() {
  g_looks++;
  g_scanning = WiFi.scanNetworks(true) != WIFI_SCAN_FAILED;
  g_blind = !g_scanning;
  g_scanAt = millis();
}

// the strongest of each name
void add(const wifi_ap_record_t& r) {
  const char* name = reinterpret_cast<const char*>(r.ssid);
  if (!*name) return;
  int at = 0;
  while (at < g_seenN && strcmp(g_seen[at].ssid, name)) at++;
  if (at < g_seenN && g_seen[at].rssi >= r.rssi) return;
  if (at == g_seenN && g_seenN < kSeen) g_seenN++;
  else if (at == kSeen && g_seen[--at].rssi >= r.rssi) return;
  while (at > 0 && g_seen[at - 1].rssi < r.rssi) {
    g_seen[at] = g_seen[at - 1];
    at--;
  }
  strlcpy(g_seen[at].ssid, name, sizeof(g_seen[at].ssid));
  g_seen[at].rssi = r.rssi;
  g_seen[at].channel = r.primary;
  g_seen[at].locked = r.authmode != WIFI_AUTH_OPEN;
}

void looked() {
  if (!g_scanning) return;
  const int n = WiFi.scanComplete();
  if (n == WIFI_SCAN_RUNNING && millis() - g_scanAt < kScanMs) return;
  g_scanning = false;
  g_blind = n < 0;
  if (n < 0) return dlog::line("hotspot: a look for networks came to nothing (%d)", n);
  g_looked = true;
  g_seenN = 0;
  for (int i = 0; i < n; i++) {
    if (const auto* r = static_cast<wifi_ap_record_t*>(WiFi.getScanInfoByIndex(i))) add(*r);
  }
  WiFi.scanDelete();
}

// ---- the page

bool sendAll(int fd, const char* data, size_t n) {
  while (n) {
    const int w = lwip_send(fd, data, n, 0);
    if (w <= 0) return false;
    data += w;
    n -= w;
  }
  return true;
}

// false: it did not go out whole
bool answer(int fd, const char* status, const char* type, const char* body, size_t n, const char* more = "") {
  char head[224];
  const int h = snprintf(head, sizeof(head),
                         "HTTP/1.1 %s\r\nContent-Type: %s\r\nContent-Length: %u\r\nCache-Control: no-store\r\n"
                         "Connection: close\r\n%s\r\n",
                         status, type, static_cast<unsigned>(n), more);
  if (sendAll(fd, head, h) && sendAll(fd, body, n)) return true;
  dlog::line("hotspot: an answer was cut short, error %d", errno);
  return false;
}

void answerJson(int fd, const JsonDocument& doc) {
  const size_t n = serializeJson(doc, g_out, kOutMost);
  answer(fd, "200 OK", "application/json", g_out, n);
}

void sendNets(int fd) {
  JsonDocument doc(cqlink::psramAllocator());
  if (!g_scanning) {
    const JsonArray list = doc["nets"].to<JsonArray>();
    for (int i = 0; i < g_seenN; i++) {
      const JsonObject o = list.add<JsonObject>();
      o["n"] = static_cast<const char*>(g_seen[i].ssid);
      o["r"] = g_seen[i].rssi;
      o["l"] = g_seen[i].locked;
    }
    if (g_blind) doc["blind"] = true;
  }
  answerJson(fd, doc);
}

void sendState(int fd) {
  JsonDocument doc(cqlink::psramAllocator());
  doc["step"] = step() == Step::Joined ? "joined" : step() == Step::Trying ? "trying" : "open";
  if (g_view.met != wlan::State::None) doc["met"] = wlan::word(g_view.met);
  if (g_view.reason) doc["reason"] = g_view.reason;
  if (g_view.unsaved) doc["unsaved"] = true;
  answerJson(fd, doc);
}

// a network to try, from the page: false is one no WiFi has
bool named(const portal::Request& r) {
  JsonDocument doc(cqlink::psramAllocator());
  if (deserializeJson(doc, r.body, r.size)) return false;
  const char *ssid = doc["ssid"] | "", *pass = doc["pass"] | "";
  const size_t s = strlen(ssid), p = strlen(pass);
  if (!s || s >= sizeof(g_try.ssid) || (p && p < 8) || p >= sizeof(g_try.pass)) return false;
  strlcpy(g_try.ssid, ssid, sizeof(g_try.ssid));
  strlcpy(g_try.pass, pass, sizeof(g_try.pass));
  Locked l;
  strlcpy(g_view.ssid, ssid, sizeof(g_view.ssid));
  g_view.met = wlan::State::None;
  g_view.reason = 0;
  g_view.unsaved = false;
  g_view.step = Step::Trying;
  return true;
}

void serve(int fd, const portal::Request& r) {
  // The phone looks whether it is on the internet, by names of its own: sent
  // here, it shows the page. And no page from elsewhere is answered.
  if (strcmp(r.host, kHost)) {
    answer(fd, "302 Found", "text/plain", "", 0, "Location: http://203.0.113.1/\r\n");
    return;
  }
  if (!r.post && !strcmp(r.path, "/nets")) return sendNets(fd);
  if (!r.post && !strcmp(r.path, "/state")) return sendState(fd);
  if (r.post && !strcmp(r.path, "/again")) {
    if (step() == Step::Open && !g_scanning) look();
    answer(fd, g_scanning ? "200 OK" : "503 Service Unavailable", "text/plain", "", 0);
    return;
  }
  if (r.post && !strcmp(r.path, "/join")) {
    const bool free = step() == Step::Open;
    if (!free || !named(r)) {
      answer(fd, free ? "400 Bad Request" : "409 Conflict", "text/plain", "", 0);
      return;
    }
    g_tryAt = millis();
    g_trying = false;
    answer(fd, "200 OK", "text/plain", "", 0);
    return;
  }
  if (r.post) {
    answer(fd, "404 Not Found", "text/plain", "", 0);
    return;
  }
  if (!strcmp(r.path, "/font")) {
    answer(fd, "200 OK", "font/woff2", reinterpret_cast<const char*>(kFont), sizeof(kFont));
    return;
  }
  if (!answer(fd, "200 OK", "text/html; charset=utf-8", kPage, sizeof(kPage) - 1)) return;
  bool first;
  {
    Locked l;
    first = !g_view.asked;
    g_view.asked = true;
  }
  if (first) note("the page was sent");
}

void hangUp(Phone& p) {
  if (p.fd >= 0) lwip_close(p.fd);
  p.fd = -1;
  if (p.text) cqlink::wipe(p.text, portal::kRequestMost + 1);  // a password may be in it
  p.n = 0;
}

void readPhone(Phone& p) {
  const int n = lwip_recv(p.fd, p.text + p.n, portal::kRequestMost - p.n, MSG_DONTWAIT);
  if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return;
  if (n <= 0) return hangUp(p);
  p.n += n;
  p.text[p.n] = 0;
  portal::Request r;
  const portal::Got got = portal::read(p.text, p.n, r);
  if (got == portal::Got::More) return;
  if (got == portal::Got::Whole) serve(p.fd, r);
  else dlog::line("hotspot: a request that cannot be read");
  hangUp(p);
}

void acceptPhone() {
  const int fd = lwip_accept(g_web, nullptr, nullptr);
  if (fd < 0) return dlog::line("hotspot: a phone could not be taken in, error %d", errno);
  Phone* to = &g_phones[0];
  for (Phone& p : g_phones) {
    if (p.fd < 0) {
      to = &p;
      break;
    }
    if (static_cast<int32_t>(p.at - to->at) < 0) to = &p;  // none free: the oldest goes
  }
  hangUp(*to);
  timeval tv{kSendMs / 1000, 0};
  lwip_setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
  to->fd = fd;
  to->at = millis();
}

void readNames() {
  uint8_t in[256], out[272];
  sockaddr_in from{};
  socklen_t len = sizeof(from);
  const int n = lwip_recvfrom(g_names, in, sizeof(in), MSG_DONTWAIT, reinterpret_cast<sockaddr*>(&from), &len);
  if (n <= 0) return;
  const uint8_t ip[4] = {kIp[0], kIp[1], kIp[2], kIp[3]};
  if (const size_t m = portal::dns(in, n, ip, out, sizeof(out))) {
    lwip_sendto(g_names, out, m, 0, reinterpret_cast<sockaddr*>(&from), len);
  }
}

// On the hotspot's own address: the network being tried is not served.
int bound(int type, uint16_t port) {
  const int fd = lwip_socket(AF_INET, type, 0);
  if (fd < 0) return -1;
  int on = 1;
  lwip_setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &on, sizeof(on));
  sockaddr_in a{};
  a.sin_family = AF_INET;
  a.sin_addr.s_addr = static_cast<uint32_t>(kIp);
  a.sin_port = htons(port);
  if (lwip_bind(fd, reinterpret_cast<sockaddr*>(&a), sizeof(a)) < 0 ||
      (type == SOCK_STREAM && lwip_listen(fd, kPhones) < 0)) {
    lwip_close(fd);
    return -1;
  }
  lwip_fcntl(fd, F_SETFL, O_NONBLOCK);
  return fd;
}

void hangUpAll() {
  for (Phone& p : g_phones) hangUp(p);
  if (g_web >= 0) lwip_close(g_web);
  if (g_names >= 0) lwip_close(g_names);
  g_web = g_names = -1;
}

void start() {
  char name[sizeof(View::name)] = "chatq-", pass[sizeof(View::pass)];
  word(name + 6, 4);
  word(pass, 12);
  // On the strongest network's channel, the likeliest to be named: the hotspot has
  // to follow the board to the channel it joins on, and a phone may lose it there.
  const int channel = g_seenN && g_seen[0].channel <= 11 ? g_seen[0].channel : 1;
  const bool up = WiFi.AP.create(name, pass, channel, 0, 2) &&
                  WiFi.AP.config(kIp, kIp, IPAddress(255, 255, 255, 0), static_cast<uint32_t>(0), kIp);
  if (up) {
    g_web = bound(SOCK_STREAM, 80);
    g_names = bound(SOCK_DGRAM, 53);
  }
  const bool ok = up && g_web >= 0 && g_names >= 0;
  {
    Locked l;
    strlcpy(g_view.name, name, sizeof(g_view.name));
    strlcpy(g_view.pass, pass, sizeof(g_view.pass));
    g_view.step = ok ? Step::Open : Step::Failed;
    g_view.why = up ? "its page did not start" : "the radio did not start";
  }
  cqlink::wipe(pass, sizeof(pass));
  note(ok ? "up" : "did not start");
}

// the network the phone named: two tries, then what they met
void tryIt() {
  if (!g_trying) {
    if (millis() - g_tryAt < kBeforeMs) return;
    g_trying = true;
    g_handed = false;
    g_saved = -1;
    g_tryAt = millis();
    wlan::use(&g_try, 1);
    return;
  }
  wlan::State met = wlan::state();
  if (met == wlan::State::Connecting) {
    if (millis() - g_tryAt < kTryMs) return;
    met = wlan::State::None;  // it never said why
  }
  const bool joined = met == wlan::State::Joined;
  if (joined && g_saved < 0) {  // the loop task has it to save first
    if (g_handed) return;
    g_handed = true;
    Locked l;
    g_joined = g_try;
    return;
  }
  const bool kept = joined && g_saved > 0;
  const uint8_t reason = joined ? 0 : wlan::reason();
  if (!kept) wlan::use(nullptr, 0);
  note(kept ? "joined the network" : joined ? "joined, not saved" : "did not join");
  {
    Locked l;
    g_view.met = met;
    g_view.reason = reason;
    g_view.unsaved = joined && !kept;
    g_view.step = kept ? Step::Joined : Step::Open;
  }
  cqlink::wipe(&g_try, sizeof(g_try));
}

}  // namespace

bool on() { return step() != Step::Off; }

void open() {
  if (!g_lock) g_lock = xSemaphoreCreateMutex();
  if (!g_seen) g_seen = static_cast<Seen*>(cqlink::psAlloc(kSeen * sizeof(Seen)));
  if (!g_out) g_out = static_cast<char*>(cqlink::psAlloc(kOutMost));
  bool ok = g_lock && g_seen && g_out;
  for (Phone& p : g_phones) {
    if (!p.text) p.text = static_cast<char*>(cqlink::psAlloc(portal::kRequestMost + 1));
    ok = ok && p.text;
  }
  g_view = View{};
  g_view.step = ok ? Step::Looking : Step::Failed;
  g_view.why = "no memory for it";
  g_seenN = g_looks = 0;
  g_looked = g_blind = false;
  if (!ok) return note("did not start, no memory");
  note("before");
  look();
}

void close() {
  hangUpAll();
  WiFi.scanDelete();
  g_scanning = false;
  WiFi.AP.end();
  cqlink::wipe(&g_try, sizeof(g_try));
  {
    Locked l;
    cqlink::wipe(&g_joined, sizeof(g_joined));
    g_view = View{};
  }
  note("closed");
}

void poll() {
  looked();
  if (step() == Step::Failed) {
    vTaskDelay(pdMS_TO_TICKS(50));
    return;
  }
  if (step() == Step::Looking) {
    // the radio may still be leaving its network: asked again until it looks
    if (g_looked || (!g_scanning && g_looks >= kLooks)) return start();
    if (!g_scanning && millis() - g_scanAt >= kLookAgainMs) look();
    vTaskDelay(pdMS_TO_TICKS(50));
    return;
  }
  if (step() == Step::Trying) tryIt();

  fd_set set;
  FD_ZERO(&set);
  int top = max(g_web, g_names);
  FD_SET(g_web, &set);
  FD_SET(g_names, &set);
  for (const Phone& p : g_phones) {
    if (p.fd < 0) continue;
    FD_SET(p.fd, &set);
    top = max(top, p.fd);
  }
  timeval tv{0, 50000};
  if (lwip_select(top + 1, &set, nullptr, nullptr, &tv) > 0) {
    for (Phone& p : g_phones) {
      if (p.fd >= 0 && FD_ISSET(p.fd, &set)) readPhone(p);
    }
    if (FD_ISSET(g_names, &set)) readNames();
    if (FD_ISSET(g_web, &set)) acceptPhone();
  }
  for (Phone& p : g_phones) {
    if (p.fd >= 0 && millis() - p.at >= kIdleMs) hangUp(p);
  }
  static uint32_t countAt = 0;
  if (millis() - countAt < 500) return;
  countAt = millis();
  const bool phone = WiFi.AP.stationCount() > 0;
  if (phone == g_view.phone) return;
  {
    Locked l;
    g_view.phone = phone;
  }
  note(phone ? "a phone is on it" : "the phone left");
}

void view(View& out) {
  if (!g_lock) {  // before the first, or no memory for it
    out = g_view;
    return;
  }
  Locked l;
  out = g_view;
}

bool take(store::Net& out) {
  if (!g_lock) return false;
  Locked l;
  if (!g_joined.ssid[0]) return false;
  out = g_joined;
  cqlink::wipe(&g_joined, sizeof(g_joined));
  return true;
}

void saved(bool ok) { g_saved = ok; }

}  // namespace spot
