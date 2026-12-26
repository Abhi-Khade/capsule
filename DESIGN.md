# Design System: Capsule (ProcSift) Website

## 1. Visual theme
A good technical manual: calm, dense, factual. The order of priority is: what it does, how to install it, why to trust it. Classic docs structure with a modern finish. No copied logos, icons or page designs.

## 2. Colour
Define as CSS variables. Follow the system theme and offer a manual toggle.

| Token | Role | Light | Dark |
|---|---|---|---|
| `--bg` | Page | `#FAFAF8` | `#16181D` |
| `--surface` | Code, sidebar, callouts | `#F1F1EC` | `#1E2127` |
| `--text` | Body and headings | `#1F2328` | `#E6E6E3` |
| `--muted` | Secondary text | `#59606A` | `#A2A9B4` |
| `--border` | Dividers | `#D8D8D2` | `#2E323A` |
| `--accent` | Links, focus, primary button | `#1F5FAD` | `#7AB0F5` |
| `--on-accent` | Text on accent | `#FFFFFF` | `#10131A` |
| `--add` | Diff added | `#1A7F37` | `#57C76B` |
| `--remove` | Diff removed | `#B42318` | `#FF8A80` |

Diffs always show `+` and `−` as well as colour.

## 3. Typography
- **Body and headings:** IBM Plex Sans, then `system-ui, sans-serif`.
- **Code:** JetBrains Mono, then `ui-monospace, monospace`. Turn ligatures off so commands read literally.
- **Sizes:** body 1rem (1.0625rem from 1200px), H1 2rem, H2 1.5rem, H3 1.2rem, small 0.875rem, code 0.9rem.
- **Line height:** 1.65 body, 1.25 headings, 1.5 code.
- **Weights:** 400 body, 600 headings and buttons.

## 4. Spacing and shape
- Spacing scale: 4, 8, 12, 16, 24, 32, 48, 64px.
- Radius: 4px. Borders: 1px. Shadows: none, except the mobile menu.

## 5. Layout
- **Top bar (56px, sticky):** name, Docs, search (only once it works), theme toggle, GitHub link.
- **Sidebar (240px):** Quickstart, Commands, CI example, Limitations, FAQ.
- **Content:** maximum 70ch.
- **On this page (200px):** wide screens only.
- **Home page order:** one-line problem statement, install command, real `diff` output, three steps (run, inspect, diff), limitations, GitHub link.

## 6. Responsive rules (mobile first)

| Width | Columns | Behaviour |
|---|---|---|
| Below 768px | Content | Sidebar in a menu drawer, 16px side padding, H1 1.6rem |
| 768–1199px | Sidebar + content | 24px padding, no "on this page" column |
| 1200px and up | Sidebar + content + contents | 32px padding, page maximum 1280px |

- Code and tables scroll inside their own box; the page never scrolls sideways.
- Touch targets are at least 44×44px.
- Test at 320, 375, 768, 1024 and 1440px, and at 200% zoom.

## 7. Components
- **Primary button:** accent fill, `--on-accent` text, 4px radius.
- **Secondary button:** transparent with a border.
- **Code block:** surface fill, border, copy button that says "Copied". Do not copy the `$` prompt.
- **Sidebar link:** active page has an accent left bar and bold text.
- **Callout:** surface fill, 3px left border, a text label such as "Note" or "Warning".
- **Links:** underlined in body text.

## 8. Motion
- Hover and focus changes: 120ms ease.
- Mobile drawer: 180ms slide.
- Optional terminal demo: starts only on click, with pause.
- Under `prefers-reduced-motion`, remove transitions.
- No parallax, particles, 3D or scroll-triggered effects.

## 9. Accessibility and performance
- Text contrast at least 4.5:1; check every pair after any colour change.
- Visible 2px accent focus outline, full keyboard use, "Skip to content" link.
- Static HTML; content readable without JavaScript.
- Aim for under 200 KB on first load, excluding the optional demo.

## 10. Content rules
- Short, plain sentences.
- Show only commands and output from the working tool.
- State limitations openly. Never claim complete process capture or proven root cause.
