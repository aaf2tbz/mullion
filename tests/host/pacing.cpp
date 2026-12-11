// a display mode's frame duration paced on the screen's refreshes (PaceToScreen), held to what it is for: a frame
// waits for the first of the screen's refreshes at or after its duration (presentDrawableAfterMinimumDuration), and
// the refreshes come a little early or late. paced, it is shown for the whole refreshes inside the duration (a
// hundredth of one short counting as whole), at least one, whether the refresh it waits for comes up to 0.4 of a
// refresh early or late, and never for longer than the duration asked. a frame rate limit's duration
// (PaceLimitToScreen) is shown for the fewest whole refreshes not shorter than it (a hundredth of one over counting as
// none), as early or late. every duration where the rate is unknown is kept as it is. every sync interval of 1 to 4
// of every mode rate from 24 to 240 Hz, and every limit from 1 to 240 frames a second, on every screen rate from 24
// to 360 Hz and the fractional rates of macOS's modes, and the rates that are not rates. and the rate a screen's
// timing gives, its mode's or, where that is none, the fastest it refreshes at, and the display mode's rate a sync
// interval counts, from the whole number Wine reports and that timing.
#include "../../src/mullion/mullion_pacing.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <limits>

int
main() {
  unsigned failures = 0, checks = 0;
  auto expect = [&](bool ok, double duration, double rate, double paced, const char *what) {
    checks++;
    if (!ok && failures++ < 16)
      printf("duration %.9f s at %.3f Hz: %.9f s, %s\n", duration, rate, paced, what);
  };
  // the refreshes a frame of `duration` is shown for when its refresh comes `early` of a refresh before its time:
  // the first refresh at or after the duration ends the frame, and a frame is shown for one at least
  auto shown = [](double duration, double rate, double early) {
    return std::max(std::ceil(duration * rate + early - 1e-9), 1.0);
  };
  auto check = [&](double duration, double rate) {
    const double paced = mullion::PaceToScreen(duration, rate);
    const double whole = std::max(std::floor(duration * rate + 0.01), 1.0);
    expect(paced <= duration, duration, rate, paced, "longer than asked");
    for (double early : {-0.4, 0.0, 0.4})
      expect(shown(paced, rate, early) == whole, duration, rate, paced,
             "not shown for the whole refreshes inside the duration");
  };
  auto check_limit = [&](double duration, double rate) {
    const double paced = mullion::PaceLimitToScreen(duration, rate);
    const double whole = std::max(std::ceil(duration * rate - 0.01), 1.0);
    for (double early : {-0.4, 0.0, 0.4})
      expect(shown(paced, rate, early) == whole, duration, rate, paced,
             "a limit not shown for the fewest whole refreshes not shorter than it");
  };
  // the rates macOS gives its modes (Wine truncates each to a whole number), and ProMotion's
  const std::array fractional{23.976, 47.952, 59.94, 119.88, 143.856, 164.835, 239.76};
  for (int screen = 24; screen <= 360 + int(fractional.size()); screen++) {
    const double rate = screen <= 360 ? screen : fractional[screen - 361];
    for (int mode = 24; mode <= 240; mode++)
      for (int interval = 1; interval <= 4; interval++)
        check(double(interval) / mode, rate);
    for (int limit = 1; limit <= 240; limit++)
      check_limit(1.0 / limit, rate);
  }
  const double nan = std::numeric_limits<double>::quiet_NaN(), inf = std::numeric_limits<double>::infinity();
  for (double rate : {0.0, -60.0, 22.9, nan, inf}) {
    expect(mullion::PaceToScreen(1.0 / 60, rate) == 1.0 / 60, 1.0 / 60, rate, mullion::PaceToScreen(1.0 / 60, rate),
           "changed where the screen's rate is unknown");
    expect(mullion::PaceLimitToScreen(1.0 / 60, rate) == 1.0 / 60, 1.0 / 60, rate,
           mullion::PaceLimitToScreen(1.0 / 60, rate), "a limit changed where the screen's rate is unknown");
  }
  for (double duration : {0.0, -1.0, inf}) {
    double paced = mullion::PaceToScreen(duration, 144), limit = mullion::PaceLimitToScreen(duration, 144);
    expect(paced == duration && limit == duration, duration, 144, paced, "changed a duration that is none");
  }
  // the cases it was written for: a 60 Hz mode on a 144 Hz screen, two refreshes and not three; a mode Wine reports as
  // 119 Hz on a 119.88 Hz screen, one refresh and not two; a 60 Hz mode on a 120 Hz screen, two refreshes however
  // early or late the third comes
  for (auto [duration, rate, refreshes] : {std::array{1.0 / 60, 144.0, 2.0}, std::array{1.0 / 119, 119.88, 1.0},
                                           std::array{1.0 / 60, 120.0, 2.0}})
    for (double early : {-0.4, 0.0, 0.4})
      expect(shown(mullion::PaceToScreen(duration, rate), rate, early) == refreshes, duration, rate,
             mullion::PaceToScreen(duration, rate), "not the refreshes its case asks");
  // a limit of 40 frames a second on a 60 Hz screen is 30 (mullion.conf), and one of 60 on a 120 Hz screen is 60
  for (auto [duration, rate, refreshes] : {std::array{1.0 / 40, 60.0, 2.0}, std::array{1.0 / 60, 120.0, 2.0}})
    for (double early : {-0.4, 0.0, 0.4})
      expect(shown(mullion::PaceLimitToScreen(duration, rate), rate, early) == refreshes, duration, rate,
             mullion::PaceLimitToScreen(duration, rate), "a limit not the refreshes its case asks");
  // the screen's rate (ScreenRefreshRate): its mode's, exact, or where the mode gives none, as a ProMotion panel's
  // may, the fastest it refreshes at (NSScreen minimumRefreshInterval); none where it gives neither
  for (auto [mode, interval, rate] : {std::array{119.88, 1.0 / 120, 119.88}, std::array{59.94, 1.0 / 59.94, 59.94},
                                      std::array{0.0, 1.0 / 120, 120.0}, std::array{0.0, 0.0, 0.0}})
    expect(std::abs(mullion::ScreenRefreshRate(mode, interval) - rate) < 1e-9, interval, mode,
           mullion::ScreenRefreshRate(mode, interval), "not the screen's rate");
  // the display mode's rate (DisplayModeRate) from the whole number Wine reports and the screen's timing: the screen's
  // own mode at its exact rate (Wine truncates 119.88 to 119, 59.94 to 59, 47.952 to 47), the screen's rate where its
  // mode gives none and Wine reports its 60 (a ProMotion panel's may), or where Wine reports none (0, or 1: the
  // hardware's default); a mode Wine emulates at another rate as it is; and 60 Hz, the hardware's default, where
  // neither is known
  for (auto [reported, mode, screen, rate] :
       {std::array{119.0, 119.88, 119.88, 119.88}, std::array{59.0, 59.94, 59.94, 59.94},
        std::array{47.0, 47.952, 47.952, 47.952}, std::array{144.0, 144.0, 144.0, 144.0},
        std::array{60.0, 0.0, 120.0, 120.0}, std::array{0.0, 60.0, 60.0, 60.0}, std::array{1.0, 59.94, 59.94, 59.94},
        std::array{60.0, 144.0, 144.0, 60.0}, std::array{60.0, 0.0, 0.0, 60.0}, std::array{0.0, 0.0, 0.0, 60.0}})
    expect(mullion::DisplayModeRate(reported, mode, screen) == rate, reported, screen,
           mullion::DisplayModeRate(reported, mode, screen), "not the display mode's rate");
  // and so a sync interval of 1 of a mode Wine reports as 119 Hz on a 119.88 Hz screen is one refresh, as is one of
  // its 60 on a 120 Hz ProMotion panel whose mode gives no rate
  for (auto [reported, mode, screen] : {std::array{119.0, 119.88, 119.88}, std::array{60.0, 0.0, 120.0}}) {
    double paced = mullion::PaceToScreen(1 / mullion::DisplayModeRate(reported, mode, screen), screen);
    for (double early : {-0.4, 0.0, 0.4})
      expect(shown(paced, screen, early) == 1, 1 / reported, screen, paced, "a sync interval of 1 not one refresh");
  }
  printf("%s: %u of %u checks wrong\n", failures ? "failed" : "passed", failures, checks);
  return failures != 0;
}
