// The start-up report: chip, flash, PSRAM, reset reason, the partition table,
// the running partition and its OTA state, and the rollback setting.
#pragma once

#include <Arduino.h>

namespace report {

// If the bootloader's rollback is compiled in, tell it this app is good, and
// say so (spec 10.3). Call once, early.
void markValidIfRollback();

// Print the whole report to Serial.
void printAll();

// Print only the heap and PSRAM figures (used again after the BLE test).
void printHeap(const char* when);

// Run esp_image_verify on the running slot, if it is linked, and print the
// result. Prints "not available" otherwise.
void printImageVerify();

}  // namespace report
