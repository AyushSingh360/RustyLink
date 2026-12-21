---
trigger: glob
globs: "**/apps/desktop/src/**"
description: "Glassmorphism design system and Windows 11 Mica performance rules."
---

# Glassmorphism UI Guardrails

1. **Single Source of Truth (`tokens.css`)**:
   - All blur radii, surface opacities, specular border colors, and noise overlay tokens must be defined in `tokens.css`.
   - Never invent ad-hoc `backdrop-blur-*`, `bg-white/*`, or `border-white/*` values in components when a token exists.
2. **3-Layer Glass Architecture**:
   - **Base layer**: Native OS Mica/Vibrancy backdrop (`html, body { background: transparent; }`).
   - **Card layer**: Translucent tinted panels (`bg-white/10` or `bg-zinc-900/45`), `backdrop-blur-xl`, 1px top-lit specular border (`border-white/20`), and faint SVG noise overlay to prevent gradient banding.
   - **Accessibility**: Always support a **Reduced Transparency** mode for readability and low-end GPUs.
3. **Performance**:
   - Avoid heavy nested `backdrop-filter` layers inside scrolling lists; keep glass surfaces to top-level containers and cards.
