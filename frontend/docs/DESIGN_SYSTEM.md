# Design system

The tokens live in `packages/brand/src/tokens.css` and are shared by the Studio and the site. The Studio renders every token and component at **`/design-system`**. That page replaces Storybook (see FRONTEND_ARCHITECTURE.md).

## Principle: colour means evidence

Neutral graphite and paper carry the whole interface. Hue is reserved for:

- **Verdicts:** pass, fail, inconclusive, plus info for neutral records.
- **Severity:** critical, high, medium, low.
- **Focus** and selection.

No hue is used for decoration, for brand accents or for section headers. If a designer wants colour on something that is not a verdict, severity or focus, the answer is no.

## Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `--paper` | `#f5f6f8` | `#111317` | Page background |
| `--surface` | `#ffffff` | `#171a1f` | Panels |
| `--sunken` | `#eceef2` | `#0c0e11` | Code, wells |
| `--line` / `--line-strong` | `#d9dce2` / `#b9bec8` | `#2a2e37` / `#3d4350` | Dividers, borders |
| `--ink` / `--ink-2` | `#16181d` / `#3a3f4a` | `#e8eaee` / `#c4c8d0` | Text |
| `--muted` / `--faint` | `#646a77` / `#8d93a0` | `#9198a5` / `#6a717e` | Secondary text |
| `--pass` | `#1b7a4b` | `#52c28c` | Pass |
| `--fail` | `#b3261e` | `#f0776c` | Fail, refused |
| `--inconclusive` | `#8f6400` | `#e2b344` | Inconclusive, stale |
| `--info` | `#4b5363` | `#a1a9b7` | Neutral records |
| `--focus` | `#2f53d4` | `#7f9cff` | Focus rings only |

Each verdict has a `-wash` background for chips and rows. Dark theme follows `prefers-color-scheme` by default, and the Studio has a toggle.

## Location patterns

Where a request may run is shown by a pattern, never by a colour, so it never competes with verdicts:

| Location | Pattern | Class |
|---|---|---|
| Owned (your hardware) | Solid | `.loc-owned` |
| Confidential provider | Diagonal hatch | `.loc-confidential` |
| External API | Outline | `.loc-external` |

The logo is built from the same three patterns. Charts use them too: the economics chart uses an ECharts decal for confidential traffic.

## Type

- **Schibsted Grotesk** for interface and display text. It is a newspaper grotesque, firm without being geometric.
- **IBM Plex Mono** for data only: hashes, sequence numbers, scores, commands, headers. It is never used as a label style.

The Studio uses a 1.2 scale from a 14px base (`--text-2xs` 11px up to `--text-6xl` 86px). The site uses 16px body text, a `.display` class for page titles, `.headline` for section titles, and `.lede` for introductions.

Rules: sentence case everywhere. No all-caps labels or eyebrows. No middle-dot meta strings. No arrows appended to links.

## Shape and depth

- `--radius-control` 5px and `--radius-panel` 8px. That's all.
- One shadow, `--float-shadow`, only for things that float: the command palette, menus and the evidence drawer.
- Panels are separated by lines, not by shadows.

## Components (Studio)

| Component | File | Notes |
|---|---|---|
| `VerdictBadge`, `VerdictGlyph` and the severity, maturity and location badges | `components/ui/status.tsx` | The only coloured elements. Each verdict has its own glyph shape as well as its colour. |
| `IntervalBar` | `components/evidence/interval-bar.tsx` | Score, 95% interval and bar on one axis. The verdict comes from the engine's evidence record; the bar only draws it. |
| `EvidenceChip`, `EvidenceInspector` | `components/evidence/evidence-inspector.tsx` | `#seq` opens the drawer with the full record, digest and chain link. |
| `Caveat`, `Unavailable`, `DemoNotice` | `components/ui/primitives.tsx` | Caveats are bordered statements, not alerts. `Unavailable` always says why and what would fix it. |
| `ReviewGated`, `DesignBox` | `components/security/review-gated.tsx` | The frame for review-gated designs. Dashed boxes mean "designed, not built". |
| `DataTable` | `components/ui/data-table.tsx` | TanStack Table v9, sortable and keyboard-navigable. |
| `QueryView` | `components/ui/query-view.tsx` | One loading, error and unavailable treatment for every query. |
| `ScalarChart`, `EChart` | `components/charts/` | ECharts SVG renderer, themed from tokens. |
| `FlowCanvas` | `components/charts/flow.tsx` | React Flow, read-only, for agent and workflow graphs. |
| `TomlView` | `components/ui/toml-view.tsx` | Line-numbered, highlighted TOML with no external editor. |
| `PageHeader` | `components/shell/page-header.tsx` | Title, maturity badge from the register, actions. |

## Motion

Motion is built on anime.js (`apps/studio/src/lib/motion.ts`, `components/motion/motion.tsx`) and shows the evidence arriving. It never invents data: every animated figure ends on the real value and every ring or bar is drawn from the records it represents.

- **Entrances.** Page headers, panels, list items and table rows play in the first time they are seen. Elements that come into view together play in one staggered wave. A list that refreshes plays its new rows in, and so does a table you re-sort.
- **Figures.** `CountUp` renders the real value and counts up to it once on first view. Screen readers and reduced motion always get the final number.
- **The Overview moment.** The posture dial draws one segment per subject, failing first, after a dot-field ripple from its centre. It then sweeps once round the ring and pulses whatever is failing. This is the Studio's one orchestrated moment.
- **Navigation.** A marker slides to the active page in the sidebar.
- **Charts.** ECharts series draw in once.
- **Safety.** Entering elements are hidden only while `<html>` has `motion-ok`, which the layout script sets before first paint and removes after 3 s if the motion code never starts. `prefers-reduced-motion` gets the finished state everywhere, with no animation.

### The public site

The site follows the same rules with its own motion layer, `components/page-motion.tsx`. An element opts in with `data-anim`, and the file's header lists the kinds. Interactive pieces use anime.js directly and check `canMove()` (`lib/motion.ts`) first.

The mark is the site's layout motif. Its four cells always mean the same thing: solid is your hardware, hatched is a confidential provider, outline is an external API, strokes are the ledger. `.mark-stage` and `.mark-figure` in `globals.css` lay the cells out from two numbers, `--c` and `--r`, which place the crossing in percent.

- **Hero** (`components/mark-stage.tsx`). The one orchestrated moment. The mark opens out to fill the page and becomes the gateway diagram: requests run along the gutters to the crossing, then enter an open cell or are refused, and each decision is written to the ledger cell. Choosing a data class resizes the cells by the rules in `examples/order-extraction/intelos.toml`. It is captioned as an illustration and shows no counts or times. It runs only while on screen with the tab visible.
- **Evidence instrument** (`components/earn-a-pass.tsx`). Sliders for sample count and correct answers. The interval and verdict come from `lib/evidence.ts`, a port of the rule in `src/eval.rs`; change both together. The first example is the recorded run, and the caption says the others are made up.
- **Engine glyphs** (`components/engine-glyph.tsx`). One small cell animation per engine, showing what it does. AegisQ stays outlined and still while it is private and unreviewed.
- **Pricing example** (`components/share-calculator.tsx`). A worked example with every assumption printed beside the result.
- **Page titles** (`components/mark-figure.tsx`). The mark again, with proportions set per page. Decorative.

With reduced motion the controls all still work, and every figure is shown still and complete.

## Accessibility

- Visible focus on every interactive element (`--focus`, 2px ring, offset).
- Keyboard: `⌘K` / `Ctrl K` command palette, `g` then a letter for navigation. Clickable table rows are focusable and open with Enter.
- Verdicts never rely on colour alone: each has a word and a glyph of its own shape.
- Charts carry `aria-label` summaries; interval bars are `role="img"` with the full numbers in the label.
