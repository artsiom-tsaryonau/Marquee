#!/usr/bin/env python3
"""Measure the sound a play check recorded from its private silent output.

  play_check_sound.py <sound.wav> [report.json]

This shows whether a game produced sound and whether it clipped or dropped out.
It cannot say whether the sound is right: listen to the file for that.
"""
import array
import json
import math
import sys

# Quieter than this is treated as silence (about -66 dBFS).
SILENCE = 16


def decibels(value):
    return round(20 * math.log10(value / 32768), 1) if value > 0 else None


def measure(data: bytes, rate=48000, channels=2) -> dict:
    samples = array.array("h")
    samples.frombytes(data[: len(data) - len(data) % 2])
    if sys.byteorder == "big":
        samples.byteswap()
    step = rate * channels  # one second
    seconds = [samples[i : i + step] for i in range(0, len(samples), step)]
    audible, peak, energy, clipped = 0, 0, 0.0, 0
    for second in seconds:
        high = max(max(second), -min(second))
        peak = max(peak, high)
        audible += high > SILENCE
        energy += sum(s * s for s in second)
        clipped += sum(1 for s in second if s >= 32767 or s <= -32768)
    count = len(samples)
    return {
        "seconds": round(count / step, 1),
        "seconds_with_sound": audible,
        "peak_dbfs": decibels(peak),
        "rms_dbfs": decibels(math.sqrt(energy / count)) if count else None,
        "clipped_share": round(clipped / count, 5) if count else 0,
        "timeline": "".join(
            "#" if max(max(s), -min(s)) > SILENCE else "." for s in seconds
        ),
    }


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as file:
        raw = file.read()
    # The recorder is stopped by a signal, so its WAV sizes may be unfinished:
    # take everything after the data chunk header.
    at = raw.find(b"data")
    report = measure(raw[at + 8 :] if at >= 0 else b"")
    if len(sys.argv) > 2:
        with open(sys.argv[2], "w") as file:
            json.dump(report, file, indent=1)
    shown = {k: v for k, v in report.items() if k != "timeline"}
    print("sound:", json.dumps(shown))


if __name__ == "__main__":
    main()
