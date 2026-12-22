# eris Design System

The visual language for every eris screen: minimalist, clean, elegant,
professional, friendly — with a distinct personality. This document is
the single source of truth; new screens MUST conform (see the review
checklist at the end) instead of introducing ad-hoc styling.

## 1. Color tokens

The palette is **user-editable** and persists inside the workspace
(`.eris/config/settings.json`). UI code MUST reference these tokens —
never hard-coded hex values (enforced by `palette_tokens_are_the_only_colors`
in `eris-ui` tests).

| Token | Default | Role |
|---|---|---|
| `background` | `#101418` | App background; never pure black |
| `surface` | `#1a2027` | Cards, panels, menus, inputs |
| `text` | `#e8ecef` | Primary text |
| `text_muted` | `#9aa7b0` | Secondary text, hints, tooltips |
| `accent` | `#4f9dff` | Primary actions, focus rings, active states |
| `accent_secondary` | `#9d7cff` | Personality accent: highlights, progress gradients, selection glow |
| `success` | `#3fb96a` | Completion, verified states |
| `warning` | `#e0a63f` | Estimates, limitations, caution |
| `danger` | `#e05555` | Errors, destructive actions, cancel-while-running |

Rules:

- One accent per visual focus: `accent` for the primary action of a
  screen; `accent_secondary` only for emphasis that carries personality
  (progress fill, selected-track glow), never for body text.
- Disabled controls: `text_muted` at reduced opacity; never a different
  hue.
- Estimation/limitation notices use `warning` — honest labeling is a
  visual language, not just text.
- Contrast: `text` on `background`/`surface` must stay ≥ 7:1 (WCAG AAA);
  `text_muted` ≥ 4.5:1.

## 2. Typography

- Font stack: system UI (`Inter`, `Segoe UI`, `Cantarell`, sans-serif).
- Scale (px / weight / usage):
  - **Title** 28 / 600 — screen titles only.
  - **Heading** 20 / 600 — section titles.
  - **Body** 16 / 400 — default text, controls.
  - **Caption** 14 / 400 — hints, tooltips, timestamps.
  - **Micro** 12 / 500 — badges, ETA, percentages (uppercase tracking +0.5 px for badges).
- Line height 1.45 for body, 1.2 for titles. No more than two type
  weights per screen (400/600).
- Numbers that update live (progress, ETA) use tabular figures to avoid
  jitter.

## 3. Spacing & layout

- 4 px base grid. Allowed steps: 4, 8, 12, 16, 24, 32, 48.
- Screen padding: 32 px desktop. Card padding: 16–24 px. Gap between
  sibling controls: 8–12 px; between groups: 24 px.
- Corner radii: 8 px cards/inputs, 12 px dialogs, 999 px pills.
- One primary column per screen, max content width 720 px, centered.
- Elevation: no shadows; depth is expressed with `surface` on
  `background` plus a 1 px `accent`-tinted border on focus only.

## 4. Iconography

- Simple line icons on a 20 px grid, 1.5 px stroke, rounded caps/joins.
- Icons never carry meaning alone: always paired with a text label or
  tooltip (accessibility + honesty).
- Allowed glyph set for the baseline UI: play, pause, stop, seek, mute,
  volume, folder, file, music-note, gear, warning-triangle, check,
  cross, info. Icons are drawn as inline paths in Slint (no icon font
  dependency).

## 5. Motion

- 150 ms ease-out for screen transitions and menu open/close.
- Progress bars animate continuously (no stepping).
- No decorative motion; respect a "reduce motion" preference when the
  platform exposes one (later enhancement, recorded as a limitation).

## 6. Screen flow

Workspace selection → ingestion → track selection → START/progress →
player/mixer (+ per-track menus) → settings. Steps appear in order; no
step exposes internal model identifiers to the user (categories are
named musically: vocals, drums, bass, other…). Disabled options are
always explained inline or via tooltip (spec: app-ui).

## 7. Review checklist (every new/changed screen)

1. [ ] Uses only palette tokens (no hex literals in `.slint`).
2. [ ] Type scale respected (Title/Heading/Body/Caption/Micro only).
3. [ ] Spacing on the 4 px grid; screen padding 32 px.
4. [ ] One primary action in `accent`; personality accents limited to
      `accent_secondary` emphasis.
5. [ ] Disabled states visible, explained (tooltip/inline), and
      unselectable.
6. [ ] Estimates/limitations marked with `warning` styling.
7. [ ] Errors render their distinct class message (10 classes).
8. [ ] Keyboard reachable: focus ring in `accent`, tab order natural.
9. [ ] Icons paired with labels; no meaning-by-icon alone.
10. [ ] Motion ≤ 150 ms, functional only.

A sample screen conforming to this document is `ui/app.slint`
(`eris-ui`): its colors come exclusively from the palette globals, and
the conformance test `palette_tokens_are_the_only_colors` fails the
build if a hex literal reappears in the UI source.