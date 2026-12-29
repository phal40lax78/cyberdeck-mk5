#include "wifi.h"

#include <WiFi.h>
#include <esp_wifi.h>
#include <freertos/FreeRTOS.h>
#include <freertos/queue.h>

#include <atomic>

#include "../link/seal.h"
#include "log.h"
#include "trace.h"

namespace wlan {

namespace {

constexpr uint32_t kRetryFirstMs = 5000;
constexpr uint32_t kRetryMostMs = 60000;
constexpr uint32_t kTryMs = 20000;     // an attempt that says nothing
constexpr uint32_t kAddressMs = 15000;  // associated, and no address

// what the event task hands to poll(), in order
struct Ev {
  uint8_t what;
  uint8_t reason;
};
enum : uint8_t { kAssociated, kGotIp, kLostIp, kDropped };

enum class Phase : uint8_t { Idle, Waiting, Trying, Associated, Joined };

QueueHandle_t g_events = nullptr;
std::atomic<State> g_state{State::None};
Phase g_phase = Phase::Idle;
std::atomic<bool> g_joining{false};
std::atomic<uint8_t> g_reason{0};
uint32_t g_since = 0;  // when the phase began
uint32_t g_wait = 0;   // Waiting: how long
uint32_t g_backoff = kRetryFirstMs;
store::Net g_nets[store::kNets] = {};
rounds::Rounds g_round;
int g_tried = 0;  // the place of the last attempt, which the core keeps the config of

void onEvent(arduino_event_id_t id, arduino_event_info_t info) {
  Ev e{kDropped, 0};
  switch (id) {
    case ARDUINO_EVENT_WIFI_STA_CONNECTED: e.what = kAssociated; break;
    case ARDUINO_EVENT_WIFI_STA_GOT_IP: e.what = kGotIp; break;
    case ARDUINO_EVENT_WIFI_STA_LOST_IP: e.what = kLostIp; break;
    case ARDUINO_EVENT_WIFI_STA_DISCONNECTED: e.reason = info.wifi_sta_disconnected.reason; break;
    default: return;
  }
  xQueueSend(g_events, &e, 0);
}

void enter(Phase p) {
  g_phase = p;
  g_joining = p == Phase::Trying;
  trace::note("wifi phase %d", static_cast<int>(p));
  g_since = millis();
}

// 25 % of jitter either way
uint32_t jitter(uint32_t ms) { return ms - ms / 4 + esp_random() % (ms / 2 + 1); }

void waitFor(uint32_t ms) {
  g_wait = ms;
  enter(Phase::Waiting);
}

// after a round: jitter, then double
void later() {
  waitFor(jitter(g_backoff));
  g_backoff = min(g_backoff * 2, kRetryMostMs);
}

State stateOf(rounds::Met met) {
  switch (met) {
    case rounds::Met::NoNetwork: return State::NoNetwork;
    case rounds::Met::NoAddress: return State::NoAddress;
    default: return State::WrongPassword;
  }
}

// a try came to nothing: on to what rounds.h says
void failed(rounds::Met met) {
  // the core's own try of a network already passed says nothing of the round
  if (g_round.at != g_tried) return waitFor(rounds::kPassMs);
  const rounds::Next next = g_round.failed(met);
  const rounds::Met said = g_round.shows(next, met);
  if (said != rounds::Met::Nothing) g_state = stateOf(said);
  if (next == rounds::Next::Over) later();
  else waitFor(next == rounds::Next::Again ? jitter(kRetryFirstMs) : rounds::kPassMs);
}

void attempt() {
  const trace::Took took("wifi join call");
  enter(Phase::Trying);
  g_tried = g_round.at;
  const store::Net& net = g_nets[g_tried];
  // the core sets the netif up; false here is a password WiFi cannot take
  if (!WiFi.STA.connect(net.ssid, net.pass, 0, nullptr, false)) {
    failed(rounds::Met::WrongPassword);
    return;
  }
  // WPA3 asks for more than the core sets: SAE by hash-to-element as well as
  // hunt-and-peck, with PMF capable
  wifi_config_t c;
  if (esp_wifi_get_config(WIFI_IF_STA, &c) == ESP_OK) {
    c.sta.sae_pwe_h2e = WPA3_SAE_PWE_BOTH;
    c.sta.pmf_cfg.capable = true;
    c.sta.pmf_cfg.required = false;
    esp_wifi_set_config(WIFI_IF_STA, &c);
  }
  cqlink::wipe(&c, sizeof(c));
  esp_wifi_connect();
}

// what a lost or refused join met (spec 8.2)
rounds::Met metBy(uint8_t reason) {
  switch (reason) {
    case WIFI_REASON_NO_AP_FOUND:
    case WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY:
    case WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD:
    case WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD:
      return rounds::Met::NoNetwork;
    case WIFI_REASON_AUTH_FAIL:
    case WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_HANDSHAKE_TIMEOUT:
    case WIFI_REASON_MIC_FAILURE:
    case WIFI_REASON_802_1X_AUTH_FAILED:
      // the first join after a restart was refused every time, with the right
      // password, and the next one taken: one refusal says nothing yet
      return g_round.refusal();
    default:
      // a failed retry keeps what the last one said, so the screen holds still
      return rounds::Met::Nothing;
  }
}

void take(const Ev& e) {
  if (g_phase == Phase::Idle) return;
  switch (e.what) {
    case kAssociated:
      enter(Phase::Associated);
      break;
    case kGotIp:
      enter(Phase::Joined);
      g_state = State::Joined;
      dlog::line("net: WiFi joined");
      g_backoff = kRetryFirstMs;
      g_round.joined(g_tried);
      break;
    case kLostIp:
      if (g_phase != Phase::Joined) break;
      enter(Phase::Associated);
      g_state = State::NoAddress;
      break;
    case kDropped:
      // our own leaving comes back late, when we are already past it
      if (e.reason == WIFI_REASON_ASSOC_LEAVE && g_phase != Phase::Associated && g_phase != Phase::Joined) break;
      dlog::line("net: WiFi dropped, reason %u", e.reason);
      g_reason = e.reason;
      if (g_phase == Phase::Joined) {
        // a lost join is no try: the round begins at this network. With one
        // network a gone one is said at once.
        const bool gone = g_round.count == 1 && metBy(e.reason) == rounds::Met::NoNetwork;
        g_state = gone ? State::NoNetwork : State::Connecting;
        waitFor(jitter(kRetryFirstMs));
      } else if (g_phase != Phase::Waiting) {
        failed(metBy(e.reason));
      }
      // the core tries once more by itself after the first drop since the start,
      // whatever setAutoReconnect says
      static bool first = true;
      if (first) {
        g_joining = true;
        g_wait = rounds::dropWait(g_wait, true);
      }
      first = false;
      break;
  }
}

}  // namespace

void begin() {
  g_events = xQueueCreate(8, sizeof(Ev));
  // the core would keep a copy of the password in its own flash otherwise,
  // where forgetting would not reach it
  WiFi.persistent(false);
  WiFi.onEvent(onEvent);
  WiFi.mode(WIFI_STA);
  WiFi.setAutoReconnect(false);
  // with the radio dozing between beacons a third of all pings to the board were
  // lost and sessions ended in silence; awake, 1 of 569. The cost is battery.
  // Bluetooth beside WiFi needs the doze on: link/ble.cpp sets it while it is up.
  WiFi.setSleep(WIFI_PS_NONE);
  // a mesh has several access points of one name: take the strongest
  WiFi.STA.setScanMethod(WIFI_ALL_CHANNEL_SCAN);
}

void use(const store::Net* nets, int count) {
  bool same = count == g_round.count;
  for (int i = 0; same && i < count; i++) {
    same = !strcmp(nets[i].ssid, g_nets[i].ssid) && !strcmp(nets[i].pass, g_nets[i].pass);
  }
  if (same && (g_phase == Phase::Joined || !count)) return;
  cqlink::wipe(g_nets, sizeof(g_nets));
  memcpy(g_nets, nets, count * sizeof(*nets));
  g_round.start(count);
  g_tried = 0;
  if (g_phase != Phase::Idle) esp_wifi_disconnect();
  xQueueReset(g_events);
  g_backoff = kRetryFirstMs;
  if (!count) {
    g_state = State::None;
    enter(Phase::Idle);
    return;
  }
  g_state = State::Connecting;
  g_reason = 0;
  attempt();
}

void poll() {
  Ev e;
  while (xQueueReceive(g_events, &e, 0) == pdTRUE) take(e);
  const uint32_t held = millis() - g_since;
  if (g_phase == Phase::Waiting && held >= rounds::kCoreTryMs) g_joining = false;
  if (g_phase == Phase::Waiting && held >= g_wait) {
    attempt();
  } else if (g_phase == Phase::Trying && held >= kTryMs) {
    failed(rounds::Met::Nothing);
    esp_wifi_disconnect();
  } else if (g_phase == Phase::Associated && held >= kAddressMs) {
    failed(rounds::Met::NoAddress);
    esp_wifi_disconnect();
  }
}

State state() { return g_state; }
bool joining() { return g_joining; }
uint8_t reason() { return g_reason; }

const char* word(State s) {
  switch (s) {
    case State::None: return "no network";
    case State::Connecting: return "connecting";
    case State::Joined: return "joined";
    case State::WrongPassword: return "wrong password";
    case State::NoNetwork: return "no such network";
    case State::NoAddress: return "no address";
  }
  return "?";
}

void ip(char* out, size_t cap) {
  out[0] = 0;
  if (state() != State::Joined) return;
  const IPAddress a = WiFi.localIP();
  snprintf(out, cap, "%u.%u.%u.%u", a[0], a[1], a[2], a[3]);
}

int rssi() {
  const int r = state() == State::Joined ? WiFi.RSSI() : 0;
  return r < 0 ? r : 1;
}

}  // namespace wlan
