---
version: alpha
name: "Halcyon"
description: "Liquid Quartz & Adaptive Chroma — a tactile smoked-quartz desktop shell and precision control studio for Windows 11."
colors:
  primary: "#7CC4FA"
  primary-hover: "#A3D7FD"
  secondary: "#E5B567"
  surface: "#0B0E14"
  surface-elevated: "#141923"
  surface-container: "#1C2331"
  ink-primary: "#EDF2F8"
  ink-muted: "#9BA8BD"
  ink-inverse: "#090C12"
  border-hairline: "#2A3447"
  danger: "#F87171"
  success: "#4ADE80"
typography:
  display-clock:
    fontFamily: "Google Sans Flex"
    fontSize: 4rem
    fontWeight: 700
    lineHeight: 1.0
    letterSpacing: "-0.03em"
  h1:
    fontFamily: "Google Sans Flex"
    fontSize: 1.75rem
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "-0.02em"
  title-md:
    fontFamily: "Google Sans Flex"
    fontSize: 1.125rem
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "-0.01em"
  body-md:
    fontFamily: "Google Sans Flex"
    fontSize: 0.9375rem
    fontWeight: 400
    lineHeight: 1.5
  label-sm:
    fontFamily: "Google Sans Flex"
    fontSize: 0.75rem
    fontWeight: 500
    lineHeight: 1.3
    letterSpacing: "0.02em"
  mono-metric:
    fontFamily: "JetBrains Mono"
    fontSize: 0.875rem
    fontWeight: 500
    lineHeight: 1.2
    fontFeature: "'tnum' 1"
rounded:
  xs: 6px
  sm: 10px
  md: 16px
  lg: 22px
  frame: 26px
  pill: 999px
spacing:
  xs: 4px
  sm: 8px
  md: 16px
  lg: 24px
  xl: 32px
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.ink-inverse}"
    typography: "{typography.body-md}"
    rounded: "{rounded.sm}"
    padding: 12px
  button-primary-hover:
    backgroundColor: "{colors.primary-hover}"
    textColor: "{colors.ink-inverse}"
    typography: "{typography.body-md}"
    rounded: "{rounded.sm}"
    padding: 12px
  toggle-master-active:
    backgroundColor: "{colors.secondary}"
    textColor: "{colors.ink-inverse}"
    typography: "{typography.title-md}"
    rounded: "{rounded.pill}"
    padding: 16px
  surface-frame:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-primary}"
    rounded: "{rounded.frame}"
    padding: 8px
  card-quartz:
    backgroundColor: "{colors.surface-elevated}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body-md}"
    rounded: "{rounded.md}"
    padding: 16px
  card-quartz-secondary:
    backgroundColor: "{colors.surface-elevated}"
    textColor: "{colors.ink-muted}"
    typography: "{typography.label-sm}"
    rounded: "{rounded.md}"
    padding: 12px
  drawer-panel:
    backgroundColor: "{colors.surface-container}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body-md}"
    rounded: "{rounded.lg}"
    padding: 20px
  input-command:
    backgroundColor: "{colors.border-hairline}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body-md}"
    rounded: "{rounded.sm}"
    padding: 12px
  badge-danger:
    backgroundColor: "{colors.danger}"
    textColor: "{colors.ink-inverse}"
    typography: "{typography.label-sm}"
    rounded: "{rounded.pill}"
    padding: 6px
  badge-success:
    backgroundColor: "{colors.success}"
    textColor: "{colors.ink-inverse}"
    typography: "{typography.label-sm}"
    rounded: "{rounded.pill}"
    padding: 6px
---

## Overview

**Halcyon** is built around the **"Liquid Quartz & Adaptive Chroma"** aesthetic: tactile smoked-obsidian glass that physically fuses into the edges of a Windows 11 monitor via true circular-arc tangent fillets (`smin`), dynamically tinted in perceptually uniform OKLCH chroma from the user's active wallpaper.

Every surface commits to a single functional archetype before a single token is applied:
- **Bar, Dock & Top Dashboard (`Monitor`):** Dense, glanceable telemetry with tabular numerals and zero marketing framing.
- **Launcher, Clipboard & Window Switcher (`Command / Inspect`):** Keyboard-first focus, sub-frame filtering, and minimal chrome.
- **Halcyon Studio (`Configure`):** Three-pane progressive disclosure (Category Rail -> Searchable Controls -> Live Mini-Viewport Preview) anchored by the 1-Tap Master Transform toggle.
- **Wallpaper & Plugin Browsers (`Explore`):** Visual-first grids (Bottom Strip, 3D Perspective Carousel, Hexagonal Honeycomb).
- **Utilities & Quick Toggles (`Operate`):** High-contrast tactile state pills with immediate 100ms feedback.

## Colors

- **Obsidian Quartz Ladder (`#0B0E14` -> `#141923` -> `#1C2331`):** Three disciplined dark luminance tiers separate the outer screen frame, floating cards, and extruding drawers without noisy borders.
- **Celeste Primary (`#7CC4FA` / hover `#A3D7FD`):** Default signature accent when no wallpaper chroma is active; replaced live by the OKLCH extracted primary seed in Adaptive Chroma mode while enforcing >= 4.5:1 WCAG AA contrast against `{colors.ink-inverse}`.
- **Halcyon Gold (`#E5B567`):** Reserved exclusively for high-importance state commitments (the Master Enable switch, active workspace highlights, and live recording accents).
- **Frost & Slate Ink (`#EDF2F8`, `#9BA8BD`):** Primary text exceeds 13:1 contrast on all quartz surfaces; secondary labels exceed 7:1 contrast on elevated cards.
- **Semantic Status (`#4ADE80` success, `#F87171` danger):** Paired strictly with explicit vector icons and labels—never color alone.

## Typography

- **Google Sans Flex (SIL OFL 1.1 Variable Font):** Drives all display clocks, panel headers, and readable body copy, leveraging its optical size (`opsz`) and roundness (`ROND`) axes to harmonize with curved liquid corners.
- **JetBrains Mono (`'tnum' 1` Tabular Numerals):** Mandatory for every clock digit, CPU/GPU percentage, temperature, network rate, countdown timer, and pixel coordinate so updating numbers never cause horizontal layout jitter.
- **Hierarchy by Scale & Weight:** Prefer size, weight, and spacing rhythm over boxing every piece of text into nested cards.

## Layout

- **4px / 8px Spatial Grid:** All padding, gaps, and bar thicknesses snap to clean 4px increments (`4`, `8`, `12`, `16`, `20`, `24`, `32`).
- **WorkArea Discipline:** `SHAppBarMessage` reserves exact screen margins for the outer frame (`8px` default) and active Bar/Dock edge so maximized Windows 11 applications never clip beneath Halcyon chrome.
- **Safe Hit Targets:** Interactive icons and dock/bar buttons maintain comfortable hit boxes with zero pixel-hunting along screen edges.

## Elevation & Depth

- **Real Smoked-Quartz Physical Glass:** Translucent drawers composite a GPU Dual-Kawase blur of the live desktop behind the exact SDF alpha mask, tinted at `0.72` surface opacity, finished with a `1px` top-inner specular highlight (`rgba(255, 255, 255, 0.08)`) and `1.5%` monochromatic optical noise.
- **Graceful Degradation (`LowEndFeatherweight` / `GamingMode`):** When `halcyon-gpu` disables blur passes, surfaces drop cleanly to crisp opaque/high-alpha obsidian cards separated by `{colors.border-hairline}` with zero visual breakdown.

## Shapes

- **Circular-Arc Liquid Fillets:** Drawers fuse into the outer screen border using true circular-arc smooth minimum (`smin`) and border sink pockets (`preOff = k * (2 - sqrt(2)) / 2`), never mushy polynomial bulges.
- **Concentric Nesting Rule:** Inner card corner radius equals `outerRadius - margin` (e.g., `42px` outer container minus `16px` margin = `26px` inner card radius on the Lock Screen).
- **Optional Material 3 Expressive Blobs:** Scalloped clovers, 8-petal flowers, and starbursts are available as 1-click toggles for desktop widgets and lock screen accents rather than forced globally.

## Components

- **`button-primary` / `button-primary-hover`:** High-emphasis commitment actions using `{colors.ink-inverse}` on `{colors.primary}` (> 10:1 contrast).
- **`toggle-master-active`:** Signature Halcyon Gold pill switch inside Halcyon Studio toggling full Windows 11 shell transformation.
- **`card-quartz` / `drawer-panel`:** Primary smoked-quartz surfaces for dashboards, inspector overlays, and settings panels.
- **`input-command`:** Instant-focus command input used in the `Win` / 3-finger touchpad Launcher and Studio fuzzy search.
- **`badge-success` / `badge-danger`:** Status indicators for active GPU mode, Panic Restore readiness, and destructive actions (`Kill`, `Uninstall`).

## Do's and Don'ts

- **DO** use uniform-stroke SVG / Material Symbols vector glyphs for every system icon, navigation tab, and widget.
- **DO** animate all drawers, workspaces, and dock icons with interruptible spring physics or the 4 expressive 6-point motion profiles, honoring `prefers-reduced-motion` and 0-FPS idle pacing.
- **DO** run `npx -y -p @google/design.md designmd lint DESIGN.md` after every token change and keep the 10-point AI-Slop Diagnostic score at **0/10**.
- **DON'T** use generic purple/indigo tech gradients, `Inter`/`Arial` default typography, emoji characters (`🚀`, `⚙️`) as structural UI icons, or decorative colored left-border accent strips on cards.
- **DON'T** slap centered heroes or equal-weight 3-card SaaS grids onto `Monitor`, `Configure`, or `Command` surfaces.
- **DON'T** waste GPU cycles blurring hidden panels or redrawing static frames at 120Hz while idle or in `GamingMode`.
