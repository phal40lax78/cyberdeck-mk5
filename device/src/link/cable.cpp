#include "cable.h"

#include <ArduinoJson.h>
#include <esp_random.h>
#include <mbedtls/md.h>

#include "../sys/nvs.h"
#include "../sys/ota.h"
#include "seal.h"
#include "snap.h"
#include "tcp.h"

namespace cqlink {
namespace cable {

namespace {

constexpr uint32_t kCodeMs = 120000;
constexpr uint32_t kAskMs = 60000;
constexpr uint32_t kAskGapMs = 60000;  // a prompt at most once a minute
constexpr int kWrongMost = 5;

char g_code[7] = {};
uint32_t g_codeAt = 0;
int g_wrong = 0;

// what a `pair` or `wifi` brought, until the tap
struct Pending {
  char id[11];
  uint8_t key[32];
  uint8_t akey[32];
  char host[textSize(kHostChars)];
  char ssid[33];
  char pass[65];
};
Pending g_pending{};
Ask g_ask = Ask::None;
char g_askName[textSize(kHostChars)] = {};
uint32_t g_askAt = 0;
bool g_asked = false;  // g_askAt holds a time

void reply(const JsonDocument& doc) {
  char line[256] = "CQ1 ";
  const size_t n = serializeJson(doc, line + 4, sizeof(line) - 5);
  line[4 + n] = '\n';
  // one write, so no other task's print lands inside the line; whole, so it may wait
  Serial.setTxTimeoutMs(kAnswerWaitMs);
  Serial.write(reinterpret_cast<const uint8_t*>(line), 4 + n + 1);
  Serial.setTxTimeoutMs(0);
}

void say(const char* t) {
  JsonDocument doc(psramAllocator());
  doc["t"] = t;
  reply(doc);
}

void refuse(const char* why) {
  JsonDocument doc(psramAllocator());
  doc["t"] = "refused";
  doc["why"] = why;
  reply(doc);
}

void dropAsk() {
  wipe(&g_pending, sizeof(g_pending));
  g_ask = Ask::None;
}

void hello() {
  JsonDocument doc(psramAllocator());
  doc["t"] = "hello";
  doc["fw"] = kFwVersion;
  doc["proto"] = kProto;
  doc["paired"] = store::paired();
  char salt64[23], check64[44];
  if (g_code[0]) {
    // check = SHA-256(salt || the code's 6 digits)
    uint8_t both[16 + 6], check[32];
    esp_fill_random(both, 16);
    memcpy(both + 16, g_code, 6);
    if (mbedtls_md(mbedtls_md_info_from_type(MBEDTLS_MD_SHA256), both, sizeof(both), check) == 0) {
      b64urlEncode(both, 16, salt64);
      b64urlEncode(check, 32, check64);
      doc["salt"] = salt64;
      doc["check"] = check64;
    }
    wipe(both, sizeof(both));
  }
  reply(doc);
}

// a text of 1 to size-1 bytes, or "" where `empty` allows it
bool take(JsonVariantConst v, char* out, size_t size, bool empty) {
  const char* s = v | "";
  const size_t n = strlen(s);
  if (n >= size || (!n && !empty)) return false;
  memcpy(out, s, n + 1);
  return true;
}

bool idOk(const char* s) {
  if (strlen(s) != 10) return false;
  for (; *s; s++) {
    if (!((*s >= 'a' && *s <= 'z') || (*s >= '2' && *s <= '7'))) return false;
  }
  return true;
}

void request(JsonObjectConst msg, bool pair) {
  if (!g_code[0]) return refuse("no-code");
  if (g_ask != Ask::None || ota::open() || (g_asked && millis() - g_askAt < kAskGapMs)) return refuse("busy");
  if (strcmp(msg["code"] | "", g_code)) {
    if (++g_wrong >= kWrongMost) closeCode();
    return refuse("code");
  }

  Pending& p = g_pending;
  bool ok = take(msg["ssid"], p.ssid, sizeof(p.ssid), pair) && take(msg["pass"], p.pass, sizeof(p.pass), true);
  if (pair) {
    ok = ok && take(msg["id"], p.id, sizeof(p.id), false) && idOk(p.id) &&
         take(msg["host"], p.host, sizeof(p.host), false) && b64urlDecode(msg["key"] | "", p.key, 32) &&
         b64urlDecode(msg["akey"] | "", p.akey, 32);
  }
  // our own PC sends none of these: no answer is owed
  if (!ok) return dropAsk();

  if (!pair) {
    g_ask = Ask::Wifi;
    strlcpy(g_askName, p.ssid, sizeof(g_askName));
  } else if (store::paired()) {
    g_ask = Ask::Replace;
    strlcpy(g_askName, p.host, sizeof(g_askName));
  } else {
    g_ask = Ask::Pair;
    strlcpy(g_askName, p.host, sizeof(g_askName));
  }
  g_askAt = millis();
  g_asked = true;
}

}  // namespace

void openCode() {
  // below the last whole million, so every code is as likely
  uint32_t r;
  do r = esp_random();
  while (r >= 4294000000u);
  snprintf(g_code, sizeof(g_code), "%06u", static_cast<unsigned>(r % 1000000u));
  g_codeAt = millis();
  g_wrong = 0;
}

void closeCode() { wipe(g_code, sizeof(g_code)); }

const char* code() { return g_code; }

void handle(const char* json, size_t n) {
  JsonDocument doc(psramAllocator());
  if (!parseBody(reinterpret_cast<const uint8_t*>(json), n, doc)) return;
  const char* t = doc["t"] | "";
  if (!strcmp(t, "hello")) hello();
  else if (!strcmp(t, "pair")) request(doc.as<JsonObjectConst>(), true);
  else if (!strcmp(t, "wifi")) request(doc.as<JsonObjectConst>(), false);
}

Ask asking() { return g_ask; }

const char* askName() { return g_askName; }

void answer(bool accept) {
  if (g_ask == Ask::None) return;
  Pending& p = g_pending;
  const bool pair = g_ask != Ask::Wifi;
  bool ok = accept;
  // a pair with no network named leaves the one that is set
  if (ok && (!pair || p.ssid[0])) ok = store::saveWifi(p.ssid, p.pass);
  if (ok && pair) ok = store::savePairing(p.id, p.key, p.akey, p.host);

  if (!ok) {
    say("declined");  // also when NVS would not keep it: the PC saves nothing
  } else if (pair) {
    char name[12];
    snprintf(name, sizeof(name), "chatq-%.5s", p.id);
    JsonDocument doc(psramAllocator());
    doc["t"] = "paired";
    doc["id"] = p.id;
    doc["name"] = name;
    reply(doc);
  } else {
    say("wifi-ok");
  }
  if (ok && p.ssid[0] && store::num(store::Num::Carrier) == store::kBle) {
    store::saveNum(store::Num::Carrier, store::kAuto);  // a WiFi just accepted is to be joined
  }
  if (ok) tcp::changed();
  dropAsk();
  closeCode();
}

void tick() {
  // no answer to a question nobody tapped: the PC says `timeout` by itself
  if (g_ask != Ask::None && millis() - g_askAt >= kAskMs) dropAsk();
  if (g_code[0] && millis() - g_codeAt >= kCodeMs) closeCode();
}

}  // namespace cable
}  // namespace cqlink
