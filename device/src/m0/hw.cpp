#include "hw.h"

#include <Wire.h>
#include <driver/spi_master.h>
#include <soc/gpio_reg.h>

#include "Arduino_GFX_Library.h"  // the vendor's bundled copy, device/lib/GFX_Library_for_Arduino
#include "TouchDrvCSTXXX.hpp"     // SensorLib 0.3.3, device/lib/SensorLib
#include "XPowersLib.h"           // XPowersLib 0.2.6, device/lib/XPowersLib (XPOWERS_CHIP_AXP2101 set in board_175c.h)

#include "../sys/log.h"
#include "../sys/trace.h"
#include "../ui/rest.h"

using namespace board;

namespace hw {

Arduino_CO5300* gfx = nullptr;

static XPowersPMU power;

struct Point {
  int id;
  int16_t x, y;
};
struct Report {
  int count;
  Point points[2];
};
// The driver's getPoint() answers 0 for a finger that has gone and for a report it
// could not read, and does not say which finger a point is.
struct Touch : TouchDrvCST92xx {
  bool report(Report& r) {
    const uint8_t ask[] = {highByte(CST92XX_READ_COMMAND), lowByte(CST92XX_READ_COMMAND), CST92XX_ACK};
    uint8_t in[CST92XX_MAX_FINGER_NUM * 5 + 5] = {};
    if (comm->writeThenRead(ask, 2, in, sizeof(in)) != 0 || comm->writeBuffer(const_cast<uint8_t*>(ask), 3) != 0) return false;
    if (in[6] != CST92XX_ACK) return false;
    const int told = in[5] & 0x7F;
    if (told > CST92XX_MAX_FINGER_NUM) return false;
    r.count = 0;
    for (int i = 0; i < told; i++) {
      const uint8_t* d = in + i * 5 + (i ? 2 : 0);
      if ((d[0] & 0x0F) != 0x06) continue;  // it has gone
      const int x = d[1] << 4 | d[3] >> 4, y = d[2] << 4 | (d[3] & 0x0F);
      // the glass is mounted the other way round
      r.points[r.count++] = {d[0] >> 4, static_cast<int16_t>(LCD_WIDTH - x), static_cast<int16_t>(LCD_HEIGHT - y)};
    }
    return true;
  }
};
static Touch touch;
static volatile uint32_t g_touchInt = 0;
static bool g_pmuOk = false;
static bool g_i2cBegun = false;
static SemaphoreHandle_t g_busLock = nullptr;
static int g_brightness = rest::kBrightDefault;  // percent
static bool g_panelOn = true;

static uint8_t panelLevel() { return (g_brightness * 255 + 50) / 100; }

// ---------------------------------------------------------------- I2C ----

// Held for a whole exchange. Wire locks each call, but what was read waits in
// its one buffer, and the touch task and the loop task both read.
struct Bus {
  Bus() { xSemaphoreTakeRecursive(g_busLock, portMAX_DELAY); }
  ~Bus() { xSemaphoreGiveRecursive(g_busLock); }
};

void i2cBegin() {
  if (g_i2cBegun) return;
  g_busLock = xSemaphoreCreateRecursiveMutex();
  Wire.begin(IIC_SDA, IIC_SCL);  // vendor: Wire.begin(IIC_SDA, IIC_SCL), default clock
  g_i2cBegun = true;
}

static const char* likelyPart(uint8_t a) {
  switch (a) {
    case PMU_ADDR:                     return "AXP2101 power management (expected)";
    case TOUCH_ADDR:                   return "CST9217 touch (expected)";
    case IMU_QMI8658_ADDR:             return "QMI8658 IMU (expected)";
    case DAC_ES8311_ADDR:              return "ES8311 audio codec (expected)";
    case ADC_ES7210_ADDR:              return "ES7210 audio ADC (expected)";
    case RTC_PCF85063_ADDR_PLAIN_BOARD: return "PCF85063 RTC (the plain 1.75 has one; the C should not)";
    case IO_TCA9554_ADDR_PLAIN_BOARD:  return "TCA9554 I/O expander (the plain 1.75 has one; the C should not)";
    case 0x6A:                         return "QMI8658 at its other address, or another sensor";
    case 0x41: case 0x42: case 0x43:   return "possibly a second ES7210 address (AD0/AD1 straps)";
    case 0x19:                         return "possibly an ES8311 at its other address";
    default:                           return "unknown";
  }
}

void i2cScan() {
  i2cBegin();
  Bus bus;
  Serial.printf("I2C scan on SDA %d SCL %d:\n", IIC_SDA, IIC_SCL);
  int found = 0;
  for (uint8_t a = 0x08; a <= 0x77; ++a) {
    Wire.beginTransmission(a);
    if (Wire.endTransmission() == 0) {
      Serial.printf("  0x%02X  %s\n", a, likelyPart(a));
      ++found;
    }
  }
  Serial.printf("  %d device(s) found\n", found);
}

// ---------------------------------------------------------------- PMU ----

bool pmuInit() {
  i2cBegin();
  Bus bus;
  // Vendor: examples/arduino/examples/03_LVGL_AXP2101_ADC_Data, setup().
  g_pmuOk = power.begin(Wire, PMU_ADDR, IIC_SDA, IIC_SCL);
  if (!g_pmuOk) return false;
  power.disableIRQ(XPOWERS_AXP2101_ALL_IRQ);
  // The cell the user fitted (2026-12-22): one Li-ion, 4.2 V full, 500 mAh.
  // 4.2 V is also the vendor's value. 200 mA is 0.4 C, gentle on a small cell
  // and roughly 3 h from flat; the end of charge is C/20 = 25 mA. XPowersLib's
  // begin() turns the TS (cell temperature) input off, so nothing here
  // watches the cell's own temperature. The precharge
  // current stays at the chip's default: XPowersLib 0.2.6's
  // setPrechargeCurr masks 2 of the register's 4 bits.
  power.setChargeTargetVoltage(XPOWERS_AXP2101_CHG_VOL_4V2);
  power.setChargerConstantCurr(XPOWERS_AXP2101_CHG_CUR_200MA);
  power.setChargerTerminationCurr(XPOWERS_AXP2101_CHG_ITERM_25MA);
  power.enableChargerTerminationLimit();
  power.enableCellbatteryCharge();
  power.enableGauge();
  power.setLowBatWarnThreshold(10);
  // Off on purpose, and written because the chip keeps its registers while the
  // cell feeds it: the gauge read 0 % at 4.15 V after the cell was fitted, and
  // a shutdown level on that figure could cut a full cell off.
  power.setLowBatShutdownThreshold(0);
  power.clearIrqStatus();
  power.enableIRQ(XPOWERS_AXP2101_PKEY_SHORT_IRQ | XPOWERS_AXP2101_PKEY_LONG_IRQ);  // PWR
  // Holding PWR for 4 s cuts the power in the chip itself, so it works even
  // when the firmware hangs. A 512 ms press starts the board again.
  power.setPowerKeyPressOffTime(XPOWERS_POWEROFF_4S);
  power.setPowerKeyPressOnTime(XPOWERS_POWERON_512MS);
  power.setLongPressPowerOFF();
  power.enableLongPressShutdown();
  // The vendor's adcOn(): the measurements the report reads.
  power.enableTemperatureMeasure();
  power.enableBattDetection();
  power.enableVbusVoltageMeasure();
  power.enableBattVoltageMeasure();
  power.enableSystemVoltageMeasure();
  // No rail is touched: no vendor Arduino sketch sets one before the panel
  // lights, so the chip's power-on defaults feed the panel and the touch chip.
  return true;
}

static const char* chargerName(xpowers_chg_status_t s) {
  switch (s) {
    case XPOWERS_AXP2101_CHG_TRI_STATE:  return "trickle";
    case XPOWERS_AXP2101_CHG_PRE_STATE:  return "pre-charge";
    case XPOWERS_AXP2101_CHG_CC_STATE:   return "constant current";
    case XPOWERS_AXP2101_CHG_CV_STATE:   return "constant voltage";
    case XPOWERS_AXP2101_CHG_DONE_STATE: return "done";
    case XPOWERS_AXP2101_CHG_STOP_STATE: return "not charging";
    default:                             return "?";
  }
}

#define M0_RAIL(NAME) \
  Serial.printf("    %-7s %s %u mV\n", #NAME, power.isEnable##NAME() ? "on " : "off", (unsigned)power.get##NAME##Voltage())

void pmuReport() {
  if (!g_pmuOk) {
    Serial.println("AXP2101: not initialised (it did not answer at 0x34)");
    return;
  }
  Bus bus;
  Serial.println("AXP2101:");
  Serial.printf("  VBUS in: %s, VBUS good: %s, VBUS %u mV\n", power.isVbusIn() ? "yes" : "no",
                power.isVbusGood() ? "yes" : "no", (unsigned)power.getVbusVoltage());
  Serial.printf("  system %u mV, chip temperature %.1f C\n", (unsigned)power.getSystemVoltage(), power.getTemperature());
  if (power.isBatteryConnect()) {
    Serial.printf("  battery: present, %u mV, %d %%\n", (unsigned)power.getBattVoltage(), power.getBatteryPercent());
  } else {
    Serial.println("  battery: not present");
  }
  Serial.printf("  charging: %s, discharging: %s, standby: %s, charger: %s\n", power.isCharging() ? "yes" : "no",
                power.isDischarge() ? "yes" : "no", power.isStandby() ? "yes" : "no", chargerName(power.getChargerStatus()));
  static const uint16_t kTargetMv[] = {0, 4000, 4100, 4200, 4350, 4400};
  const uint8_t vol = power.getChargeTargetVoltage();
  const uint8_t cc = power.getChargerConstantCurr();  // 0..8 are 25 mA steps from 0 (1..3 unused), then 100 mA steps
  const unsigned ccMa = cc <= 8 ? cc * 25u : 200u + (cc - 8u) * 100u;
  Serial.printf("  charge setup: to %u mV at %u mA, ends below %u mA (end limit %s), low warn %u %%, shutdown level %u %%\n",
                vol < 6 ? kTargetMv[vol] : 0u, ccMa, power.getChargerTerminationCurr() * 25u,
                power.isChargerTerminationLimit() ? "on" : "off", 5u + power.getLowBatWarnThreshold(),
                (unsigned)power.getLowBatShutdownThreshold());
  Serial.println("  rails (the vendor changes none; which one feeds the panel is T2-1's to find out):");
  M0_RAIL(DC1);
  M0_RAIL(DC2);
  M0_RAIL(DC3);
  M0_RAIL(DC4);
  M0_RAIL(DC5);
  M0_RAIL(ALDO1);
  M0_RAIL(ALDO2);
  M0_RAIL(ALDO3);
  M0_RAIL(ALDO4);
  M0_RAIL(BLDO1);
  M0_RAIL(BLDO2);
  M0_RAIL(CPUSLDO);
  M0_RAIL(DLDO1);
  M0_RAIL(DLDO2);
}

void powerOff() {
  if (!g_pmuOk) return;
  {
    Bus bus;
    power.shutdown();
  }
  delay(1000);
}

bool codec(const uint8_t (*regs)[2], size_t n) {
  Bus bus;
  for (size_t i = 0; i < n; i++) {
    Wire.beginTransmission(DAC_ES8311_ADDR);
    Wire.write(regs[i], 2);
    if (Wire.endTransmission() != 0) return false;
  }
  return true;
}

int batteryPercent() {
  if (!g_pmuOk) return -1;
  Bus bus;
  if (!power.isBatteryConnect()) return -1;
  return power.getBatteryPercent();
}

#if CHATQ_DEV
int fakeCable = -1;
#endif

Supply supply() {
#if CHATQ_DEV
  if (fakeCable >= 0) return {fakeCable == 1, fakeCable == 1};
#endif
  if (!g_pmuOk) return {};
  Bus bus;
  return {power.isVbusIn(), power.isCharging()};
}

// -------------------------------------------------------------- touch ----

// One touch as the touch task sees it, from where it began to where it is or ended.
struct Finger {
  int16_t x0, y0, x, y;
  bool down;
  uint32_t at;  // when it came down
  bool two;     // another finger has come down beside it
};
// The last touches, number n at n % kKept: a tap that came and went while a page
// was being drawn waits here behind the one before it.
constexpr uint32_t kKept = 4;
static Finger g_fingers[kKept]{};
static uint32_t g_fingerN = 0;  // the newest one's number, from 1
static portMUX_TYPE g_fingerMux = portMUX_INITIALIZER_UNLOCKED;
static TaskHandle_t g_touchTask = nullptr;

constexpr uint32_t kLiftMs = 25;    // after a report without the finger: one may be a miss
constexpr uint32_t kSilentMs = 100;  // after no report at all

static void IRAM_ATTR touchIsr() {
  g_touchInt = g_touchInt + 1;
  BaseType_t woken = pdFALSE;
  vTaskNotifyGiveFromISR(g_touchTask, &woken);
  portYIELD_FROM_ISR(woken);
}

// Reads the chip at each INT edge, in a task of its own: the loop task draws,
// and a report not read before the next one is lost.
//
// Read only after an INT edge, as the vendor does. Polling without one was
// tried on the board (2026-12-22): the idle chip does not answer, and after
// the first such read every I2C call on the bus fails with
// ESP_ERR_INVALID_STATE. The chip pulses INT for each report while a finger
// rests (13 edges in one short tap).
static void touchTask(void*) {
  Report r;
  uint32_t lastMs = 0, goneMs = 0;  // goneMs: the first report without the finger, 0 for none
  int id = -1;                      // the chip's number for the finger followed, -1 for none
  // Fingers that lay beside the one followed, a bit each: the hand that holds the
  // board. None of them is a touch when the followed one lifts, only when it comes again.
  uint32_t others = 0, heardMs = 0;
#if CHATQ_DEV
  uint32_t beganMs = 0, gap = 0, reads = 0, misses = 0, bad = 0, two = 0;
#endif
  for (;;) {
    const bool edge = ulTaskNotifyTake(pdTRUE, id >= 0 ? pdMS_TO_TICKS(10) : portMAX_DELAY) > 0;
    bool good = false;
    if (edge) {
      Bus bus;
      good = touch.report(r);
    }
    const uint32_t now = millis();
    const Point* p = nullptr;
    bool beside = false;  // a finger that was not there has come beside the one followed
    if (good) {
      uint32_t here = 0;
      for (int i = 0; i < r.count; i++) {
        here |= 1u << (r.points[i].id & 31);
        if (!p && (id < 0 ? !(others >> (r.points[i].id & 31) & 1) : r.points[i].id == id)) p = &r.points[i];
      }
      if (now - heardMs > kSilentMs) others = 0;
      heardMs = now;
      others &= here;
      beside = p && id >= 0 && here & ~others & ~(1u << (p->id & 31));
      if (p) others |= here & ~(1u << (p->id & 31));
    }
    if (p) {
      portENTER_CRITICAL(&g_fingerMux);
      if (id < 0) {
        g_fingerN++;
        g_fingers[g_fingerN % kKept] = {p->x, p->y, p->x, p->y, true, now};
      } else {
        Finger& f = g_fingers[g_fingerN % kKept];
        f.x = p->x;
        f.y = p->y;
        f.two = f.two || beside;
      }
      portEXIT_CRITICAL(&g_fingerMux);
#if CHATQ_DEV
      if (id < 0) {
        beganMs = now;
        gap = reads = misses = bad = two = 0;
      } else {
        gap = max(gap, now - lastMs);
      }
      reads++;
      if (r.count > 1) two++;
      if (goneMs) misses++;
#endif
      id = p->id;
      lastMs = now;
      goneMs = 0;
      continue;
    }
    if (id < 0) continue;
    if (good && !goneMs) goneMs = max(now, uint32_t{1});  // not `| 1`: later than now, the wait is over at once
#if CHATQ_DEV
    if (edge && !good) bad++;
#endif
    if ((goneMs && now - goneMs >= kLiftMs) || now - lastMs > kSilentMs) {
      portENTER_CRITICAL(&g_fingerMux);
      Finger& f = g_fingers[g_fingerN % kKept];
      f.down = false;
      portEXIT_CRITICAL(&g_fingerMux);
#if CHATQ_DEV
      trace::note("finger %d,%d to %d,%d in %u ms, %u reads, gap %u, lift seen %d ms, misses %u, bad %u, two %u", f.x0,
                  f.y0, f.x, f.y, (unsigned)(lastMs - beganMs), (unsigned)reads, (unsigned)gap,
                  goneMs ? (int)(goneMs - lastMs) : -1, (unsigned)misses, (unsigned)bad, (unsigned)two);
#endif
      id = -1;
      goneMs = 0;
    }
  }
}

bool touchInit() {
  i2cBegin();
  // Vendor: 13_LVGL_Widgets.ino setup(). The vendor drives TP_RST with
  // digitalWrite and never sets the pin to OUTPUT first; this does.
  pinMode(TP_RST, OUTPUT);
  digitalWrite(TP_RST, LOW);
  delay(30);
  digitalWrite(TP_RST, HIGH);
  delay(50);
  delay(1000);  // the vendor waits a full second here

  touch.setPins(TP_RST, TP_INT);
  if (!touch.begin(Wire, TOUCH_ADDR, IIC_SDA, IIC_SCL)) return false;
  touch.sleep();  // the vendor's order: sleep, then reset
  touch.reset();
  // over the loop task, which draws
  if (xTaskCreatePinnedToCore(touchTask, "touch", 4096, nullptr, 3, &g_touchTask, 1) != pdPASS) return false;
  attachInterrupt(TP_INT, touchIsr, FALLING);
  return true;
}

const char* touchModel() { return touch.getModelName(); }

uint32_t touchIntCount() { return g_touchInt; }

static uint32_t g_told = 0;  // the touch touchRead() tells, or told last
static bool g_telling = false;

bool touchWaits() {
  portENTER_CRITICAL(&g_fingerMux);
  const bool waits = g_telling || g_told != g_fingerN;
  portEXIT_CRITICAL(&g_fingerMux);
  return waits;
}

bool touchTwo() {
  portENTER_CRITICAL(&g_fingerMux);
  const bool two = g_fingers[g_told % kKept].two;
  portEXIT_CRITICAL(&g_fingerMux);
  return two;
}

bool touchRead(int16_t& x, int16_t& y, uint32_t& at) {
  // Every touch is told whole, however late this is called: first where it
  // began, then where it is, then that it ended. A swipe that came and went
  // while a page was being drawn is still a swipe, and two taps are two.
  static int16_t lastX = 0, lastY = 0;
  static uint32_t lastAt = 0;
  uint32_t& n = g_told;
  bool& down = g_telling;
  portENTER_CRITICAL(&g_fingerMux);
  const uint32_t newest = g_fingerN;
  if (!down && n != newest) {
    n = newest - n >= kKept ? newest - kKept + 1 : n + 1;
    lastX = g_fingers[n % kKept].x0;
    lastY = g_fingers[n % kKept].y0;
    lastAt = g_fingers[n % kKept].at;
    down = true;
  } else if (down) {
    const Finger f = g_fingers[n % kKept];
    if (newest - n >= kKept) {
      down = false;  // written over
    } else if (f.x != lastX || f.y != lastY) {
      lastX = f.x;
      lastY = f.y;
    } else {
      down = f.down;
    }
  }
  portEXIT_CRITICAL(&g_fingerMux);
  x = lastX;
  y = lastY;
  at = lastAt;
  return down;
}

// ------------------------------------------------------------ display ----

#if CHATQ_DEV
// The panel bus's speed for the speed test: kept over a restart, not over power off.
RTC_NOINIT_ATTR static uint32_t g_bus80;
constexpr uint32_t kBus80 = 0x80808080;
int busMhz() { return g_bus80 == kBus80 ? 80 : 40; }
void busMhz(int mhz) { g_bus80 = mhz == 80 ? kBus80 : 0; }
#endif

static int busHz() {
#if CHATQ_DEV
  return busMhz() * 1000000;
#else
  return ESP32QSPI_FREQUENCY;
#endif
}

// ---- blocks on the bus's interrupts, by a device of our own on the vendor's bus

static spi_device_handle_t g_sender = nullptr;
static spi_transaction_t g_sends[kSends][3];

static_assert(LCD_CS < 32);
static void IRAM_ATTR csLow(spi_transaction_t*) { REG_WRITE(GPIO_OUT_W1TC_REG, 1u << LCD_CS); }
static void IRAM_ATTR csHigh(spi_transaction_t*) { REG_WRITE(GPIO_OUT_W1TS_REG, 1u << LCD_CS); }

static bool senderInit() {
  spi_device_interface_config_t c = {};  // as Arduino_ESP32QSPI::begin has it, but for the queue
  c.command_bits = 8;
  c.address_bits = 24;
  c.mode = ESP32QSPI_SPI_MODE;
  c.clock_speed_hz = busHz();
  c.spics_io_num = -1;
  c.flags = SPI_DEVICE_HALFDUPLEX;
  c.queue_size = kSends * 3;
  c.pre_cb = csLow;
  c.post_cb = csHigh;
  return spi_bus_add_device(ESP32QSPI_SPI_HOST, &c, &g_sender) == ESP_OK;
}

void send(int slot, int x, int y, int w, int h, const uint16_t* px) {
  spi_transaction_t* t = g_sends[slot];
  const int from[2] = {x + LCD_COL_OFFSET, y}, n[2] = {w, h};
  for (int i = 0; i < 2; i++) {  // the columns, then the rows
    const int to = from[i] + n[i] - 1;
    t[i] = {};
    t[i].flags = SPI_TRANS_USE_TXDATA | SPI_TRANS_MULTILINE_CMD | SPI_TRANS_MULTILINE_ADDR;
    t[i].cmd = 0x02;
    t[i].addr = (i ? CO5300_W_PASET : CO5300_W_CASET) << 8;
    t[i].length = 32;
    t[i].tx_data[0] = from[i] >> 8;
    t[i].tx_data[1] = from[i];
    t[i].tx_data[2] = to >> 8;
    t[i].tx_data[3] = to;
  }
  t[2] = {};
  t[2].flags = SPI_TRANS_MODE_QIO;
  t[2].cmd = 0x32;
  t[2].addr = CO5300_W_RAMWR << 8;
  t[2].length = w * h * 16;
  t[2].tx_buffer = px;
  t[2].user = &t[2];
  for (int i = 0; i < 3; i++) ESP_ERROR_CHECK(spi_device_queue_trans(g_sender, &t[i], portMAX_DELAY));
}

int sent(bool wait) {
  spi_transaction_t* t;
  while (spi_device_get_trans_result(g_sender, &t, wait ? portMAX_DELAY : 0) == ESP_OK) {
    if (t->user) return (t - g_sends[0]) / 3;
  }
  return -1;
}

void (*beforeCommand)() = nullptr;

void sendOver() {
  // the vendor's class leaves out a window it has set last, and send() has set others since
  gfx->startWrite();
  gfx->writeAddrWindow(0, 0, 2, 2);
  gfx->writeAddrWindow(0, 0, 4, 4);
  gfx->endWrite();
}

bool displayInit() {
  // Vendor: 01_HelloWorld.ino and 13_LVGL_Widgets.ino, the same two calls.
  Arduino_DataBus* bus = new Arduino_ESP32QSPI(LCD_CS /* CS */, LCD_SCLK /* SCK */, LCD_SDIO0 /* SDIO0 */,
                                               LCD_SDIO1 /* SDIO1 */, LCD_SDIO2 /* SDIO2 */, LCD_SDIO3 /* SDIO3 */,
                                               true /* shared: send() has the bus between its calls */);
  gfx = new Arduino_CO5300(bus, LCD_RESET /* RST */, 0 /* rotation */, LCD_WIDTH /* width */,
                           LCD_HEIGHT /* height */, LCD_COL_OFFSET /* col_offset1 */, 0, 0, 0);
  // begin() with the vendor's speed: 40 MHz, SPI mode 0 (ESP32QSPI_FREQUENCY and
  // ESP32QSPI_SPI_MODE in Arduino_ESP32QSPI.h). Not overridden.
  if (!gfx->begin(busHz()) || !senderInit()) return false;
  gfx->setBrightness(panelLevel());
  gfx->fillScreen(0x0000);
  return true;
}

// ------------------------------------------------------------ buttons ----

void buttonsReport() {
  pinMode(BTN_BOOT, INPUT);
  pinMode(BTN_PWR, INPUT);
  Serial.printf("buttons: BOOT GPIO%d reads %d, PWR GPIO%d reads %d (hold a key and run info again)\n", BTN_BOOT,
                digitalRead(BTN_BOOT), BTN_PWR, digitalRead(BTN_PWR));
  Serial.printf("touch INT GPIO%d: %d falling edges since start\n", TP_INT, (int)g_touchInt);
}

// A pin's debounced level. True once per change; `level` is the new level.
static bool pinChanged(int pin, int& level, int& raw, uint32_t& since) {
  const int now = digitalRead(pin);
  if (now != raw) {
    raw = now;
    since = millis();
  }
  if (raw == level || millis() - since < 30) return false;
  level = raw;
  return true;
}

Button buttonPressed() {
  static bool begun = false;
  static int boot = 1, bootRaw = 1, pwr = 1, pwrRaw = 1;
  static uint32_t bootSince = 0, pwrSince = 0, pmuMs = 0;
  if (!begun) {
    begun = true;
    pinMode(BTN_BOOT, INPUT_PULLUP);
    pinMode(BTN_PWR, INPUT);
    boot = bootRaw = digitalRead(BTN_BOOT);
    pwr = pwrRaw = digitalRead(BTN_PWR);
  }
  // GPIO3 is only reported: PWR is taken from the AXP2101, as the vendor does.
  if (pinChanged(BTN_PWR, pwr, pwrRaw, pwrSince)) Serial.printf("GPIO%d now %d\n", BTN_PWR, pwr);
  if (pinChanged(BTN_BOOT, boot, bootRaw, bootSince)) {
    Serial.printf("BOOT %s\n", boot ? "up" : "down");
    if (!boot) return Button::Boot;
  }
  // A restart in the middle of a read can leave the chip deaf to the first word, and
  // without it there is no PWR key and no battery until the next start.
  if (!g_pmuOk && millis() - pmuMs >= 2000) {
    pmuMs = millis();
    if (pmuInit()) dlog::line("power: the AXP2101 answered late");
  }
  if (g_pmuOk && millis() - pmuMs >= 50) {
    pmuMs = millis();
    Bus bus;
    power.getIrqStatus();
    const bool shortPress = power.isPekeyShortPressIrq();
    const bool longPress = power.isPekeyLongPressIrq();
    if (shortPress || longPress) power.clearIrqStatus();
    if (shortPress && longPress) return Button::None;  // a failed read gives every bit set
    if (longPress) Serial.println("PWR held: 4 s in all cuts the power");
    if (shortPress) {
      Serial.println("PWR pressed");
      return Button::Pwr;
    }
  }
  return Button::None;
}

void screenOn(bool on) {
  if (!gfx) return;
  if (beforeCommand) beforeCommand();
  g_panelOn = on;
  if (on) {
    gfx->displayOn();
    gfx->setBrightness(panelLevel());
  } else {
    gfx->displayOff();
  }
}

void brightness(int percent) {
  percent = constrain(percent, 0, 100);
  if (percent == g_brightness) return;
  g_brightness = percent;
  // a sleeping panel is not written; screenOn(true) takes it from here
  if (!gfx || !g_panelOn) return;
  if (beforeCommand) beforeCommand();
  gfx->setBrightness(panelLevel());
}

}  // namespace hw
