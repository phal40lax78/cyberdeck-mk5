// What WiFi tries next among the kept networks. A round goes through each once;
// one that is not found is passed at once, any other failure gets a second try.
// No Arduino here: the vectors build tests it (test/vectors_main.cpp).
#pragma once

#include <stdint.h>

namespace rounds {

constexpr int kMost = 4;  // the networks kept
constexpr uint32_t kPassMs = 500;     // on to the next network of a round
constexpr uint32_t kCoreTryMs = 4000;  // the core's own try after the first drop: 3 s of it seen

// what a try met, the greater saying more
enum class Met : uint8_t { Nothing, NoNetwork, NoAddress, WrongPassword };
// the same network again, the next one, or the round is over
enum class Next : uint8_t { Again, Pass, Over };

struct Rounds {
  int count = 0;
  int at = 0;  // the network to try, by place
  int passed = 0;
  bool again = false;  // its second try is the one under way
  Met worst = Met::Nothing;  // of the round
  uint8_t refused[kMost] = {};  // of the password, since the last join

  void start(int n) {
    *this = Rounds{};
    count = n;
  }

  // the round after a lost join begins at the one that was joined
  void joined(int place) {
    start(count);
    at = place;
  }

  // one refusal says nothing yet, the second does
  Met refusal() {
    if (refused[at] < 2) refused[at]++;
    return refused[at] >= 2 ? Met::WrongPassword : Met::Nothing;
  }

  Next failed(Met met) {
    if ((!passed && !again) || met > worst) worst = met;
    if (met != Met::NoNetwork && !again) {
      again = true;
      return Next::Again;
    }
    again = false;
    at = (at + 1) % count;
    if (++passed < count) return Next::Pass;
    passed = at = 0;  // the next round begins from the front
    return Next::Over;
  }

  // What the screen is to say after failed(); Nothing holds what it says. With
  // one network there is nothing to flicker between, so it says each at once.
  Met shows(Next next, Met met) const {
    if (next == Next::Over) return worst;
    return count == 1 ? met : Met::Nothing;
  }
};

// The core tries once more by itself after the first drop since the start: a
// wait then is at least that long, so no other network's config cuts across.
inline uint32_t dropWait(uint32_t wait, bool first) { return first && wait < kCoreTryMs ? kCoreTryMs : wait; }

}  // namespace rounds
