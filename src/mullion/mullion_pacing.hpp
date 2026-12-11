#pragma once
#include <algorithm>
#include <cmath>

namespace mullion {

// a frame waits for the first of the screen's refreshes at or after its duration (presentDrawableAfterMinimumDuration),
// so a duration of whole refreshes sits on one: a refresh a little early, or a duration a little long (1/119 s for a
// mode Wine reports as 119 Hz on a 119.88 Hz screen), shows the frame a refresh later. a frame to be shown for
// `refreshes` is paced half a refresh before the last of them, so that it lands on that one
inline double
PacedRefreshes(double refreshes, double screen_rate) {
  return (refreshes - 0.5) / screen_rate;
}

// a rate to pace on: unknown where it is none (a display mode's slowest is 23.976 Hz)
inline bool
IsPacingRate(double screen_rate) {
  return screen_rate >= 23 && std::isfinite(screen_rate);
}

// the rate a screen refreshes at (WMTScreenTiming): its mode's, or where the mode gives none
// (CGDisplayModeGetRefreshRate is 0 for a display that does not sweep, as a ProMotion panel's may) the fastest it
// refreshes at; 0 unknown
inline double
ScreenRefreshRate(double mode_refresh_rate, double minimum_refresh_interval) {
  if (mode_refresh_rate > 0)
    return mode_refresh_rate;
  return minimum_refresh_interval > 0 ? 1 / minimum_refresh_interval : 0;
}

// how long a frame of a swap chain's sync interval is shown for at least, given that of the display mode's refreshes
// it is and the screen's refresh rate. a mode Wine emulates (MetalSharp's MetalFX display) leaves the screen at its
// own refresh, on which 1/60 s is 2.4 of a 144 Hz screen's refreshes: the frame is shown for the whole refreshes in
// its duration, a hundredth of one short counting as whole, and at least one. the duration is never made longer, and
// is kept where the rate is unknown
inline double
PaceToScreen(double duration, double screen_rate) {
  if (!(duration > 0) || !std::isfinite(duration) || !IsPacingRate(screen_rate))
    return duration;
  double refreshes = std::max(std::floor(duration * screen_rate + 0.01), 1.0);
  return std::min(duration, PacedRefreshes(refreshes, screen_rate));
}

// the same for a frame rate limit's duration (d3d11.preferredMaxFrameRate), which a frame is shown for at least: the
// fewest whole refreshes that are not shorter, a hundredth of one over counting as none, so that 40 frames a second on
// a 60 Hz screen are 30
inline double
PaceLimitToScreen(double duration, double screen_rate) {
  if (!(duration > 0) || !std::isfinite(duration) || !IsPacingRate(screen_rate))
    return duration;
  return PacedRefreshes(std::max(std::ceil(duration * screen_rate - 0.01), 1.0), screen_rate);
}

} // namespace mullion
