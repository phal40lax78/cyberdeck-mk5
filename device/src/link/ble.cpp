#include "ble.h"

#include <Arduino.h>
#include <NimBLEDevice.h>
#include <esp_wifi.h>
#include <freertos/FreeRTOS.h>
#include <freertos/message_buffer.h>

#include <atomic>

#include "mem.h"
#include "packets.h"

// In the place of NimBLE's own two, by the linker (platformio.ini).
extern "C" void* __wrap_nimble_platform_mem_malloc(size_t n) {
  return heap_caps_malloc(n, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
}
extern "C" void* __wrap_nimble_platform_mem_calloc(size_t n, size_t size) {
  return heap_caps_calloc(n, size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
}

namespace cqlink {
namespace ble {

namespace {

constexpr const char* kService = "445ac63d-253a-49c7-b55b-7c58443ddd35";
constexpr const char* kRx = "445ac63e-253a-49c7-b55b-7c58443ddd35";  // the PC writes
constexpr const char* kTx = "445ac63f-253a-49c7-b55b-7c58443ddd35";  // the device notifies

constexpr size_t kNeeds = 60 * 1024;      // a start that fails for memory hangs core 0
constexpr size_t kQueue = 32 * 1024;      // PSRAM: what comes while the link task is busy
constexpr uint32_t kQueueWaitMs = 1000;   // a full queue holds the PC's next write back this long
constexpr uint32_t kListenMs = 10000;     // connected and not listening: Windows takes seconds
constexpr uint32_t kSendMs = 5000;        // a frame of 8 KB takes about one second

// what the queue's messages start with
constexpr uint8_t kOpened = 'O', kPacket = 'P';

StaticMessageBuffer_t g_queueState;
MessageBufferHandle_t g_queue = nullptr;

// Moves with each connect and each disconnect: odd while there is a connection.
std::atomic<uint32_t> g_turn{0};
std::atomic<uint16_t> g_handle{0};
std::atomic<uint32_t> g_since{0};
std::atomic<bool> g_listens{false};

// the link task's
bool g_up = false;
uint32_t g_open = 0;  // the turn of the connection that opened, 0 with none
uint32_t g_next = 0;  // the one to say Opened of, 0 with none
NimBLEServer* g_server = nullptr;
NimBLECharacteristic* g_tx = nullptr;
Cutter g_cutter;

// ---- on the NimBLE host's task

void push(uint8_t what, const void* data, size_t n) {
  static uint8_t m[1 + kRoomMax];
  if (n > kRoomMax) return;  // the characteristic takes no more
  m[0] = what;
  memcpy(m + 1, data, n);
  // One that does not fit is lost: the next number is then out of step, which
  // ends the session.
  xMessageBufferSend(g_queue, m, n + 1, pdMS_TO_TICKS(kQueueWaitMs));
}

struct Server : NimBLEServerCallbacks {
  void onConnect(NimBLEServer*, NimBLEConnInfo& c) override {
    g_handle = c.getConnHandle();
    g_since = millis();
    g_listens = false;
    g_turn++;
  }
  void onDisconnect(NimBLEServer*, NimBLEConnInfo&, int) override { g_turn++; }
};

struct Rx : NimBLECharacteristicCallbacks {
  // the answer to the write goes out after this returns
  void onWrite(NimBLECharacteristic* c, NimBLEConnInfo&) override {
    const NimBLEAttValue v = c->getValue();
    push(kPacket, v.data(), v.size());
  }
};

struct Tx : NimBLECharacteristicCallbacks {
  void onSubscribe(NimBLECharacteristic*, NimBLEConnInfo&, uint16_t what) override {
    if (!(what & 1)) return;
    g_listens = true;
    const uint32_t turn = g_turn;
    push(kOpened, &turn, sizeof(turn));
  }
};

}  // namespace

bool start(const char* name) {
  if (g_up) return true;
  if (heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT) < kNeeds) return false;
  if (!g_queue) {
    auto* store = static_cast<uint8_t*>(psAlloc(kQueue));
    if (!store) return false;
    g_queue = xMessageBufferCreateStatic(kQueue, store, &g_queueState);
  }
  xMessageBufferReset(g_queue);
  g_turn = 0;
  g_open = g_next = 0;
  esp_wifi_set_ps(WIFI_PS_MIN_MODEM);  // both radios at once need it (sys/wifi.cpp)
  g_up = true;
  if (!NimBLEDevice::init(name)) {
    stop();
    return false;
  }
  NimBLEDevice::setMTU(517);
  static Server server;
  static Rx rx;
  static Tx tx;
  g_server = NimBLEDevice::createServer();
  g_server->setCallbacks(&server, false);
  g_server->advertiseOnDisconnect(true);
  NimBLEService* s = g_server->createService(kService);
  s->createCharacteristic(kRx, NIMBLE_PROPERTY::WRITE, kRoomMax)->setCallbacks(&rx);
  g_tx = s->createCharacteristic(kTx, NIMBLE_PROPERTY::NOTIFY, kRoomMax);
  g_tx->setCallbacks(&tx);
  NimBLEAdvertising* a = NimBLEDevice::getAdvertising();
  a->enableScanResponse(true);  // the service fills the first packet, the name goes here
  a->addServiceUUID(kService);
  a->setName(name);
  if (a->start()) return true;
  stop();
  return false;
}

void stop() {
  if (!g_up) return;
  NimBLEDevice::deinit(true);
  esp_wifi_set_ps(WIFI_PS_NONE);
  g_server = nullptr;
  g_tx = nullptr;
  g_open = 0;
  g_turn = 0;
  g_up = false;
}

bool up() { return g_up; }

What poll(const uint8_t*& data, size_t& size) {
  static uint8_t m[1 + kRoomMax];
  if (!g_up) return What::None;
  const uint32_t turn = g_turn;
  if (turn % 2 && !g_listens && millis() - g_since > kListenMs) {
    g_since = millis();
    g_server->disconnect(g_handle);
  }
  if (g_next) {
    g_open = g_next;
    g_next = 0;
    g_cutter = Cutter();
    return What::Opened;
  }
  while (const size_t n = xMessageBufferReceive(g_queue, m, sizeof(m), 0)) {
    if (m[0] == kOpened) {
      memcpy(&g_next, m + 1, sizeof(g_next));
      if (!g_open) return poll(data, size);
      g_open = 0;
      return What::Closed;
    }
    if (!g_open) continue;  // of a connection already let go
    data = m + 1;
    size = n - 1;
    return What::Packet;
  }
  // only once all it sent is taken: a `bye` comes right before the end
  if (g_open && g_open != g_turn) {
    g_open = 0;
    return What::Closed;
  }
  return What::None;
}

bool send(const uint8_t* frame, size_t n) {
  static uint8_t packet[kRoomMax];
  const uint16_t handle = g_handle;
  const uint32_t begun = millis();
  for (size_t at = 0; at < n;) {
    if (!g_open || g_open != g_turn) return false;
    const size_t size = g_cutter.next(frame, n, at, packet, packetRoom(g_server->getPeerMTU(handle)));
    while (!g_tx->notify(packet, size, handle)) {  // the stack is full
      if (g_open != g_turn || millis() - begun > kSendMs) return false;
      vTaskDelay(pdMS_TO_TICKS(3));
    }
  }
  return true;
}

void close() {
  if (g_open && g_open == g_turn) g_server->disconnect(g_handle);
  g_open = 0;
}

const char* word() { return !g_up ? "off" : g_turn % 2 ? "connected" : "waiting"; }

}  // namespace ble
}  // namespace cqlink
