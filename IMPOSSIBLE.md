# What Tonearm could not do

Goals that failed their check, with what was measured. Try again when something changes.

## 2026-12-25: a turning record under 1% of the processor without a graphics card

- **Status:** OPEN
- **Goal:** record turning, compositor below +1% CPU, on Windows without graphics hardware.
- **Failing check:** `packaging/budget.ps1` on Windows 11 and Server 2025 build machines.
- **Measured:** full rate 1.5 to 2.0%, 30 steps a second 1.2 to 1.3%, 20 steps 1.0 to 1.17%, an 8 pixel dot 0.86 to 1.25%, still 0.02%.
- **Why:** Windows then composes in software and any motion costs about 1%, however small.
- **Instead:** the record stays still on such machines.
- **Next time, try:** measuring on a machine with a graphics card, which the build machines don't have.

## 2026-12-25: a Mac download under 25 MB

- **Status:** OPEN
- **Failing check:** `Tonearm.dmg` is 28 MB, one app for Apple silicon and Intel.
- **Why:** both halves carry the 13 MB of baked light.
- **Next time, try:** keeping the light once, as a file beside the program.
