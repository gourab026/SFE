# Effects

> **Status:** Implemented. Owner's brief (2026-12-08): glitch and particles, off by default, respecting Reduce motion; "keep the details minimal and userfriendly".

## 1. Requirements

Some users want SFE to feel alive, in keeping with its terminal look. Effects are decoration only: they must never slow the file list, never flash enough to harm anyone, and stay out of the way of people who turn motion off.

## 2. User experience

Settings → Theme → Effects has two switches under Element glow, both off:

- **Glitch on folder change**: "The folder name flickers briefly when you open a folder." The current folder's name in the header shows three quick frames of split colour, about a quarter of a second.
- **Drifting particles**: "Soft dots drift slowly behind the sidebar." About 30 small dots in the accent colour rise slowly behind the sidebar's items and come back at the bottom.

Both stay still while Reduce motion is on (Settings → Theme → Motion) or the desktop turns animations off; the switches keep their state for when motion is allowed again. Settings search finds them as "glitch" and "particles".

## 3. Technical design

`src/ui/effects.rs` holds the two settings in thread-locals, set from preferences like `motion` (`effect_glitch`, `effect_particles`, default false).

**Glitch.** `breadcrumbs::set_location` compares the folder name shown before with the new one and, when it changed, calls `effects::glitch` on the new name label. A tick callback cycles the classes `glitch-1..3` (40 ms each, 240 ms in all), which set `text-shadow` offsets in `@strata_accent`, `@strata_danger` and `@strata_highlight`, then removes them and ends. A second glitch within one second is skipped, which keeps it far under the three-flashes-a-second limit (WCAG 2.3.1); only a text label changes, never a large area.

**Particles.** `effects::particle_layer` makes a `GtkDrawingArea` that sits as the main child of an overlay in the sidebar shell, with the sidebar's scroller over it. While particles are on, the shell gets `with-particles`, which makes the scroller and list transparent so the dots show through; the shell keeps the surface colour. One tick callback advances the dots and redraws at most every 33 ms, with steps capped at 0.1 s. It runs only while the layer is mapped, its window is active and animations are allowed; it is removed otherwise, so a hidden or background window costs nothing. Changes to SFE's Reduce motion, the desktop's `gtk-enable-animations` and the switches restart or stop every layer.

Rejected: GL shaders (`GskGLShader` is deprecated since GTK 4.16) and anything over the file list.

## 4. Acceptance and proof

| ID | Done when | How to check |
|---|---|---|
| AC-1 | Both switches are off by default and saved | Preference fixture and setter tests |
| AC-2 | A glitch lasts at most 240 ms and never repeats within a second | `ui::effects` unit tests |
| AC-3 | Dots stay inside the layer, rise and wrap; a long pause does not make them jump | `ui::effects` unit tests |
| AC-4 | Nothing runs while motion is reduced or the window is inactive | Code review of `Layer::sync`; manual check on Xvfb |
| AC-5 | Strings exist in all 13 locales | `i18n::` tests |

## 5. Open questions

None.
