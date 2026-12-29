// The cable (spec 7.2): the `CQ1 ` lines on the USB serial, the code on the
// screen, and the one question a `pair` or a `wifi` puts to the user. Loop
// task only, and no screen code: src/ui/ shows what this holds. No line is
// echoed or logged.
#pragma once

#include <Arduino.h>

namespace cqlink {
namespace cable {

// what `hello` and `stat` say of this firmware
// (a macro too: the image's own descriptor, sys/appdesc.cpp, needs the literal)
#define CHATQ_FW "0.5.0"
constexpr const char* kFwVersion = CHATQ_FW;
// Which of the two firmwares this is, as `stat` says it. tools/image.py finds
// the whole mark in the image.
#ifdef CHATQ_PANEL
#define CHATQ_UI "panel"
#else
#define CHATQ_UI "character"
#endif
constexpr const char* kUiMark = "chatq-ui=" CHATQ_UI;
constexpr const char* kUi = kUiMark + 9;
constexpr int kProto = 1;
constexpr size_t kLineMax = 1024;  // the newline counted
constexpr uint32_t kAnswerWaitMs = 100;  // for room on the port; other prints do not wait

enum class Ask : uint8_t { None, Pair, Replace, Wifi };

// A new code, good for 120 s: when a code screen opens. It needs the radio on.
void openCode();
void closeCode();    // the screen was left
const char* code();  // "" when none is live

// What followed "CQ1 " on a line.
void handle(const char* json, size_t n);

Ask asking();
// the name of the PC that asks, or of the network for Wifi
const char* askName();
// the tap: saves, answers on the cable and ends the code
void answer(bool accept);

// the code's 120 s and the question's 60 s
void tick();

}  // namespace cable
}  // namespace cqlink
