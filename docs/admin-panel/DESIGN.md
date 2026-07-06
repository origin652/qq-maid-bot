# qq-maid-bot Admin Console — Design System

## Product
"小女仆机器人" (Maid Bot) — a self-hosted AI Agent bot. This is its admin console: a desktop
web panel where a single admin logs in with a static token and performs full CRUD over the bot's
business resources — Todos, Memories, RSS, Sessions, and Provider/model config — and where the
admin acts as the confirmer for memory drafts and high-risk todo operations (replacing the
original chat-based confirmation flow).

## Target device
Desktop-first. 1440px baseline, scales to laptop. Sidebar navigation, high information density.
Tables/lists are primary; editing happens in slide-in drawers, never on dedicated detail pages.

## Visual style (brand)
A warm, gentle "maid" personality — management shouldn't feel cold. Soft rounded corners,
warm low-contrast surfaces, gentle transitions. Keep modern editorial restraint: generous
type scale, clear hierarchy, quiet generous whitespace, no skeuomorphism, no heavy gradients.
Regard it as a calm, warm dashboard — approachable but efficient — not a toy.

Modern aesthetic values to honor:
- Restraint over decoration; every accent earns its place.
- Strong type hierarchy via size/weight, not lines and boxes.
- Content breathes; chrome recedes.
- Motion is subtle and purposeful (state feedback), never theatrical.

## Color palette (warm, light-first)
Ecosystem: warm off-white paper, ink primary text, a soft apricot/coral accent for the brand,
plus calm status colors. Avoid pure white #ffffff and pure black; prefer warm neutrals.

- `--bg`: #FBF8F4 (warm paper background, app canvas)
- `--surface`: #FFFFFF (cards/panels, slightly lifted)
- `--surface-2`: #F4EFE8 (subtle nested surface, table hover, drawer scrim)
- `--border`: #E7DFD4 (warm hairline, low contrast)
- `--ink`: #2A2520 (primary text, warm near-black)
- `--ink-2`: #6B6055 (secondary text, labels, captions)
- `--ink-3`: #9C9082 (tertiary, placeholders, disabled)
- `--accent`: #E8936A (apricot-coral, brand accent — primary actions, selected nav, links)
- `--accent-soft`: #F8E4D6 (accent tint — selected row fill, hover pill background)
- `--accent-ink`: #8C4A2C (accent on-accent text / pressed state)

Status colors:
- `--ok`: #5AA675 (calm green — healthy, success)
- `--warn`: #D9963E (warm amber — pending, needs attention)
- `--err`: #D4584E (soft red — error, offline)
- `--info`: #6C94B0 (muted blue — informational)

Muted pastel tints for status badges: ok@18%, warn@18%, err@18% over `--surface`.

Optional dark theme (lower priority, design tokens so it can be added later) inverts surfaces
to warm-charcoal: `--bg` #1E1A17, `--surface` #2A2420, `--ink` #F2EBE2 — keep accent identical.

## Typography
Modern, humanist, friendly but precise. System UI stack with good fallbacks; warm, round letterforms
over cold geometric ones.

- `--font-display`: "Inter", "Segoe UI", system-ui, sans-serif — headings, brand, key numbers.
- `--font-body`: "Inter", "Segoe UI", system-ui, sans-serif — body, labels, tables.
- `--font-mono`: "JetBrains Mono", "SF Mono", ui-monospace, monospace — ids, codes, tokens, json.

Scale (desktop): page title 24/600, section 16/600, body 14/400, label 12/600 uppercase tracking
0.04em (table headers, field labels), data/value 14/500, big metric 28/600. Line-height 1.5 body,
1.2 headings.

## Radius, spacing, elevation
Soft and rounded as the personality:

- `--r-sm`: 8px (badges, tags, small inputs)
- `--r-md`: 12px (buttons, inputs, list rows)
- `--r-lg`: 16px (cards, panels, table containers)
- `--r-xl`: 20px (modals, drawers)
- `--r-pill`: 999px (pills, status badges, nav active indicator)

Spacing scale (4px base): 4, 8, 12, 16, 24, 32, 48. Sidebar width 248px. Max content width 1600px.

Elevation (soft, warm shadow — never harsh):
- `--shadow-1`: 0 1px 2px rgba(42,37,32,0.04) (resting cards/inputs)
- `--shadow-2`: 0 4px 16px rgba(42,37,32,0.08) (hover, dropdowns)
- `--shadow-3`: 0 16px 48px rgba(42,37,32,0.12) (drawers, modals)

## Motion
Gentle, 200-260ms ease-out. Drawer slide-in 260ms. Row hover surfaces lift to accent-soft with a
120ms transition. Feedback is quiet — confirm a success with a soft accent fade, never a bounce.
Respect `prefers-reduced-motion`.

## Layout & navigation
Persistent left sidebar (248px): brand mark + name "小女仆 · Console" at top, primary nav groups
(Dashboard · Inbox · Resources [Todos, Memories, RSS, Sessions, Providers]), and a single
"心跳状态/Provider/Model" mini card pinned at the bottom mirroring the original console spirit.
Main content area: top context bar (breadcrumb + page actions), then the page content on warm-paper
background with 24px padding.

Tables/lists are the heroes: dense rows, 13–14px, clear column alignment, sortable headers,
inline row actions on hover, selected row filled with accent-soft. Empty states are warm and
helpful (a short sentence + a single primary action). Destructive actions confirm inline.

Editing happens in a right-side drawer (480–560px) sliding over a soft scrim — never a separate
page. Forms use grouped fields with 12px gaps, supportive helper text, warm error understates.

## Components to design
Login (single token field, centered, warm), Layout shell (sidebar + topbar + content), Dashboard
(health cards + mini metrics + recent activity feed + pending-count callouts), Inbox (confirmation
queue with approve/reject — the confirmer cockpit), Resource list (generic for Todos/Memories/RSS/
Sessions/Providers with per-resource columns + row actions), Edit drawer (form), Confirm dialog
(soft alert), Pills/badges (status + scope/owner), Toast (gentle feedback), Empty state.

## Iconography & imagery
Line icons, 1.5px stroke, rounded joins; warm ink color, accent only for active/primary.
Subtle "maid" personality hinted sparingly (a small mark in the sidebar header), not plastered
across the UI. Avoid stock illustrations; prefer characterful empty-state line marks.

## Voice & tone
Calm, warm, encouraging, second-person singular ("你"). Act as a reliable colleague, never
pedantic. Confirmations read like "在记下了，确认保存这条？" not "操作成功".