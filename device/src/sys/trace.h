// The dev build's record of slow loop passes and of every touch, kept in memory:
// what happens while nobody reads the serial port can be read afterwards, with
// the `slow` command. Nothing of it is in the plain build.
#pragma once

#include <Arduino.h>

namespace trace {

#if CHATQ_DEV
void begin();
// Any task: a line of the record.
void note(const char* fmt, ...) __attribute__((format(printf, 1, 2)));
// Loop task: what ran since the mark before was `stage`.
void mark(const char* stage);
// Loop task, at a pass's end: a slow one is noted with its stages.
void pass();
// The record to the serial port, which empties it.
void print();
// Any task: notes what took 5 ms or more, from here to the end of the block.
struct Took {
  explicit Took(const char* what) : what_(what), at_(micros()) {}
  ~Took() {
    if (micros() - at_ >= 5000) note("%s took %lu ms", what_, static_cast<unsigned long>((micros() - at_) / 1000));
  }
  const char* what_;
  uint32_t at_;
};
#else
inline void note(const char*, ...) {}
inline void mark(const char*) {}
struct Took {
  explicit Took(const char*) {}
};
#endif

}  // namespace trace
