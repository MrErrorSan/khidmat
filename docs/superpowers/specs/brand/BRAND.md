# Khidmat brand

**Name:** Khidmat (Urdu خدمت, "service"). It's always written "Khidmat"; use `khidmat` in identifiers.

**Logo:** خ (khā, the first letter of خدمت) on a plum tile, with its dot drawn as an on/off switch: the service and
the app's one action. Same tile as Raasta's (30/32, radius 8, white mark), so the two read as siblings. Chosen
2026-12-14 by the owner (round 2, "D1"; what each round tried and why it missed:
[history/FLAWS.md](history/FLAWS.md)).

- [khidmat-logo.svg](khidmat-logo.svg): the full-colour mark, for the app icon, the title bar, the installer and the
  README. (2026-12-14, UI audit: "the About section" dropped; UI-SPEC's About has no logo.)
- [khidmat-logo-mono.svg](khidmat-logo-mono.svg): one colour (`currentColor`), for places that need a single colour.

| Colour | Hex | Use |
|---|---|---|
| Plum (main) | `#7d3c8f` | Logo tile, the switch's knob |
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
- **Small sizes:** at 16 px the switch reads as a short bar above the letter. That's expected; the letter's shape
  carries the mark.
- **Why plum:** not green or grey (the tray badges and the Running colour must read against it), not Raasta's
  crimson (the two icons sit side by side in the tray), not blue (the Windows default accent).
