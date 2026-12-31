# Khidmat brand

**Name:** Khidmat (Urdu خدمت, "service"). It's always written "Khidmat"; use `khidmat` in identifiers.

**Logo:** خ (khā, the first letter of خدمت) in nastaliq, the script Urdu is written in, with its dot drawn as an on/off
switch that is on: the service and the app's one action. The letter has a short roof, a thin joint and a deep bowl that
swells low on the left. It is one flat colour on a transparent ground, with no tile.

Chosen 2026-12-30 by the owner (round 4, "1, nastaliq"). It replaces the letter on a plum tile of 2026-12-14, because that
letter had one stroke width throughout, its switch turned into a dash at 16 px, and it only worked on its tile. What each
round tried and why it missed: [history/FLAWS.md](history/FLAWS.md). Every size and place:
[the round's sheet](../../../mocks/logo/brand.html).

- [khidmat-logo.svg](khidmat-logo.svg): the full-colour mark, for the app icon, the title bar, the installer and the
  README. (2026-12-14, UI audit: "the About section" dropped; UI-SPEC's About has no logo.)
- [khidmat-logo-mono.svg](khidmat-logo-mono.svg): one colour (`currentColor`), for places that need a single colour.

The app's files in `crates/khidmat-app/assets` (`khidmat.ico`, `logo-32.png`, `logo-64.png` and a copy of the SVG) are made
from khidmat-logo.svg by [scripts/make-icons.py](../../../../scripts/make-icons.py). Run it after any change to the mark.

| Colour | Hex | Use |
|---|---|---|
| Logo plum | `#a04fb7` | The logo, on light and dark. One step lighter than the accent: without a tile, `#7d3c8f` is only 2.3:1 on a dark taskbar (`#202020`). This is 3.3:1 there, and 4.2:1 on a light one (`#eeeeee`) |
| Plum (main) | `#7d3c8f` | The app's accent in light, below |
| Deep | `#3a1446` | Text on the tint |
| Tint | `#f1e1f5` | Light backgrounds behind the logo (installer, README) |

**Rules:**

- **The brand colour is also the app's accent, by default** (2026-12-14, owner; spec D18). Unlike Raasta, whose UI
  always takes the Windows accent. The app follows Windows light and dark:

  | Theme | Accent | Text on accent |
  |---|---|---|
  | Light | `#7d3c8f` | `#ffffff` (7.2:1) |
  | Dark | `#d2a4e2` | `#000000` (10.1:1) |

  Settings › `Use the Windows accent colour` (off by default) replaces it with the Windows accent. The logo, tray
  icon and installer stay plum either way.
- **Tray icon:** the full-colour mark at 16 px with Raasta's state badge in the bottom-right corner: check on green
  when at least one service runs, off on grey when none (UI-SPEC, Tray).
  The badge covers the right half of the bowl. At 16 px the switch, the head and the bowl's left side show beside it.
- **Small sizes:** at 16 px the switch still shows its knob, and the head is only two pixels tall. That's expected.
- **Why plum:** not green or grey (the tray badges and the Running colour must read against it), not Raasta's
  crimson (the two icons sit side by side in the tray), not blue (the Windows default accent).
