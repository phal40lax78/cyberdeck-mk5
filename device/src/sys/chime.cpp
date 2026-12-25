#include "chime.h"

#include <Arduino.h>
#include <driver/i2s_std.h>
#include <math.h>

#include <atomic>

#include "../m0/hw.h"

namespace chime {

namespace {

constexpr int kRate = 16000;
constexpr int kFrames = 160;            // 10 ms a piece
constexpr float kFirst = 987.77f, kSecond = 1318.51f;  // B5, E6
constexpr int kSecondAt = 1760;         // samples: 110 ms after the first
constexpr int kLong = kRate * 6 / 10;

// The vendor's order for playing (07_ES8311, es8311_init with MCLK 256 times
// the rate, 16 bits, the codec as slave), without the microphone's part.
constexpr uint8_t kStart[][2] = {
    {0x00, 0x1F}, {0x00, 0x00}, {0x00, 0x80},                              // reset, power on
    {0x01, 0x3F}, {0x02, 0x00}, {0x03, 0x10}, {0x04, 0x10}, {0x05, 0x00},  // clocks
    {0x06, 0x03}, {0x07, 0x00}, {0x08, 0xFF},
    {0x09, 0x0C}, {0x0A, 0x0C},                                            // I2S, 16 bits
    {0x0D, 0x01}, {0x0E, 0x02}, {0x12, 0x00}, {0x13, 0x10}, {0x37, 0x08},  // the DAC and its output
};
// Its analog parts off again.
constexpr uint8_t kStop[][2] = {{0x32, 0x00}, {0x12, 0x02}, {0x0E, 0xFF}, {0x0D, 0xFA}, {0x00, 0x1F}};

std::atomic<bool> g_busy{false};
std::atomic<int> g_percent{0};

// a struck note, `n` samples after it began
float note(float hz, int n) {
  if (n < 0) return 0;
  const float t = n / static_cast<float>(kRate), w = 2 * static_cast<float>(M_PI) * hz * t;
  return min(1.0f, n / 48.0f) * expf(-9 * t) * (sinf(w) + 0.25f * sinf(2 * w));
}

void sound(int percent) {
  i2s_chan_handle_t out = nullptr;
  i2s_chan_config_t chan = I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_AUTO, I2S_ROLE_MASTER);
  chan.dma_desc_num = 4;
  chan.dma_frame_num = kFrames;
  chan.auto_clear = true;
  if (i2s_new_channel(&chan, &out, nullptr) != ESP_OK) return;
  i2s_std_config_t std = {};
  std.clk_cfg = I2S_STD_CLK_DEFAULT_CONFIG(kRate);
  std.slot_cfg = I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_STEREO);
  std.gpio_cfg.mclk = static_cast<gpio_num_t>(board::PIN_ES7210_MCLK);
  std.gpio_cfg.bclk = static_cast<gpio_num_t>(board::PIN_ES7210_BCLK);
  std.gpio_cfg.ws = static_cast<gpio_num_t>(board::PIN_ES7210_LRCK);
  std.gpio_cfg.dout = static_cast<gpio_num_t>(board::PIN_ES8311_DOUT);
  std.gpio_cfg.din = I2S_GPIO_UNUSED;
  // 0xBF is 0 dB and a step is half a dB: 100 % is that, 20 % is 24 dB below
  const uint8_t volume[][2] = {{0x32, static_cast<uint8_t>(0xBF - (100 - constrain(percent, 1, 100)) * 6 / 10)}};
  if (i2s_channel_init_std_mode(out, &std) == ESP_OK && i2s_channel_enable(out) == ESP_OK) {
    if (hw::codec(kStart, sizeof(kStart) / 2) && hw::codec(volume, 1)) {
      pinMode(board::PIN_PA, OUTPUT);
      digitalWrite(board::PIN_PA, HIGH);
      static int16_t piece[kFrames * 2];
      const int lead = kRate / 20, all = lead + kLong + kFrames * 5;  // the amplifier wakes; what is queued is played out
      for (int at = 0; at < all; at += kFrames) {
        for (int i = 0; i < kFrames; i++) {
          const int n = at + i - lead;
          const float v = n < kLong ? note(kFirst, n) + note(kSecond, n - kSecondAt) : 0;
          piece[i * 2] = piece[i * 2 + 1] = static_cast<int16_t>(constrain(v * 11000, -32000.0f, 32000.0f));
        }
        size_t put = 0;
        if (i2s_channel_write(out, piece, sizeof(piece), &put, 200) != ESP_OK) break;
      }
      digitalWrite(board::PIN_PA, LOW);
    }
    hw::codec(kStop, sizeof(kStop) / 2);
    i2s_channel_disable(out);
  }
  i2s_del_channel(out);
}

void task(void*) {
  int was;
  do {
    do sound(was = g_percent);
    while (g_percent != was && g_percent > 0);
    g_busy = false;
    // one more look: play() may have left another level just before that
  } while (g_percent != was && g_percent > 0 && !g_busy.exchange(true));
  vTaskDelete(nullptr);
}

}  // namespace

void play(int percent) {
  g_percent = percent;
  if (percent <= 0 || g_busy.exchange(true)) return;
  // over the loop task, or a frame being drawn would tear the sound
  if (xTaskCreatePinnedToCore(task, "chime", 4096, nullptr, 4, nullptr, 0) != pdPASS) g_busy = false;
}

}  // namespace chime
