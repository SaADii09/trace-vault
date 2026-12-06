# TraceVault — Baseline Design Audit Report (Stage 1, Task #23)

TL;DR FOR SAAD:
- What happened: Completed the Stage 1 baseline audit of `apps/web` — a human-eyed source audit of every design-surface file plus a Roast Pass #1 by the repo-local `vision-qa` subagent over all 7 real baseline screenshots in `docs/screenshots/`.
- Status · Next: Baseline average is **4.9/10 with zero dimensions at or above 9.0** — the current UI is a default Next.js/Tailwind shell with none of the target "vault of receipts" identity. Next: Stage 2 rebuild (fonts, semantic tokens, portfolio frame, flamegraph-as-hero, responsive passes) per the ordered fix list below, then Stage 3 serial-slot E2E screenshots.
- Action needed from Saad: None. One recorded decision (keep the Next 14 / React 18 / Tailwind 3 stack — design pass only, no framework upgrade) follows the handoff's own recommendation.

**Auditor:** `worker-trace-vault` (project agent, self-owned per Task #23 playbook §4)
**Date:** 2026-12-06 · **Baseline commit:** `ff55b63` · **Rubric:** playbook §3 (10 dimensions)
**Target identity (playbook §2.1):** archive-teal `#0F766E` on ink `#0A0F0D`, warm paper `#FAF9F6` light surface · Fraunces headings + IBM Plex Sans body · flamegraph as hero artefact, lineage threads, ledger-row hairlines · "a vault of receipts you can audit"

---

## 1. Method

Two independent passes, combined:

1. **Source pass (this agent):** read every design-surface file — `tailwind.config.js`, `src/app/globals.css`, `src/app/layout.tsx`, `src/app/page.tsx`, all four route pages, the five `components/ui/*` primitives, `ColdStartBanner`, `FlamegraphView`, `BenchmarkChart`.
2. **Roast Pass #1 (`vision-qa` subagent, read-only):** all 7 baseline PNGs — `01-home`, `02-cold-start-page`, `03-flamegraph-live`, `04-flamegraph-selected`, `05-flamegraph-empty`, `06-policy-verdict`, `07-benchmark`.

## 2. Baseline scores (/10)

| # | Dimension | Score | Core evidence |
|---|---|---|---|
| 1 | Typography & font hierarchy | **6** | Zero custom fonts anywhere (`globals.css` is 9 lines of Tailwind directives; `layout.tsx` never imports `next/font`). No modular scale, no `tabular-nums` on live metrics (07-benchmark). Body measure ~90–110ch. |
| 2 | Colour system & contrast | **5** | Tailwind slate/white defaults *are* the identity — `theme.extend` in `tailwind.config.js` is literally empty. No accent teal, no ink surface, no semantic tokens, no dark surface. |
| 3 | Borders, surfaces & elevation | **6** | Uniform `rounded-lg border-slate-200 bg-white shadow-sm` cards; radii consistent but no 1px hairline token discipline, no ledger-row hairlines; soft shadow elevation on white. |
| 4 | Headings, spacing & visual rhythm | **5** | Ad-hoc Tailwind steps, no 4/8px scale; four equal-weight feature cards on home and four equal KPI cards on benchmark — no single focal point per screen. |
| 5 | Layout & information IA | **6** | Flamegraph trace-list/waterfall split is logically grouped, but the homepage grid is four equal cards (competing chrome) and the footer is a grey afterthought. |
| 6 | Multi-device responsiveness | **4** | `lg:grid-cols-2` flamegraph layout means the 5-column trace table stacks on mobile; tables use `overflow-auto`/`overflow-x-auto` (scroll instead of adapting); recharts bar chart at 375px is the highest-risk element per the handoff. |
| 7 | Readability & microcopy | **4** | "Stub in Step 1; built in Step 6." placeholder copy on all four homepage cards; empty flamegraph state is unstyled text ("Flamegraph placeholder — no trace loaded.") with no CTA; trace IDs truncate mid-hash. |
| 8 | Interactive states & motion | **5** | Buttons have `focus-visible:ring-2 ring-slate-400` (weak ring) and hover colours, but nothing confirms active/disabled states, no purposeful motion, no CLS strategy. Banner buttons are `px-2 py-1 text-xs` — sub-44px touch targets. |
| 9 | Accessibility & keyboard UX | **5** | Good bones (`header`/`main`/`footer`/`nav aria-label` exist; banner is `role=status aria-live=polite` with shape-first status glyphs), but no skip link, unlabelled pills, sub-44px controls, contrast unverified. |
| 10 | Portfolio "wow" & personal craft | **3** | Reads as a generated SaaS template; zero teal/ink/paper identity, no portfolio frame (no `SAAD AHMAD` wordmark, no Resume/Contact), no flamegraph hero on the homepage. |

**Average: 4.9/10. Hard exit bar (≥ 9.5 avg, zero < 9.0): breached on all ten dimensions.** This is a full rebuild, exactly as the handoff predicted.

## 3. Definite defects (ordered fix list)

Each fix names its dimension target. Ordering follows the handoff's fix list with source-pass confirmations.

1. **[BLOCKING, Stage 1] Playwright pin.** `@playwright/test` ^1.48.0 + `playwright` 1.48.0 resolve chromium-1140, which is **absent from the shared cache**; the documented `TV_E2E_CHANNEL=chromium` fallback therefore cannot start offline. Bump both to **1.65.2** (resolves cached 1255). One-line, test-only, no download. → dimensions 6 (Stage 3 must be able to run at all).
2. **[DECISION] Keep the stack.** Next 14.2.35 / React 18.3.1 / Tailwind 3.4.14 stay — a framework upgrade is out of scope for a pre-deploy *design* pass and multiplies risk (handoff fix 2). Recorded; flag to Saad only if he disagrees.
3. **Type pairing.** Add Fraunces (headings) + IBM Plex Sans (body) via `next/font` in `layout.tsx`; define a real type scale in `globals.css` (no arbitrary `text-3xl`/`text-xs` literals); `font-feature-settings`/`tabular-nums` on every metric table and KPI. → dim 1.
4. **Semantic token layer.** Extend the empty `theme.extend` in `tailwind.config.js`: archive-teal `#0F766E` primary, ink `#0A0F0D`, warm paper `#FAF9F6`, hairline border token, chart tokens; `globals.css` body moves onto tokens; the `components/ui/*` primitives re-point from raw `slate-*` literals to semantic classes. → dim 2, 3.
5. **Portfolio frame.** Shared chrome per playbook §2.1: `SAAD AHMAD` wordmark top-left, nav `Work · Resume · Contact` top-right, footer with repo name + one-line "what it proves" + GitHub handle. One shared focus-ring style, 8px grid. Interiors stay 100% bespoke (no homogenisation). → dim 5, 10.
6. **Homepage rebuild.** Replace the four-equal-cards grid and the "Stub in Step 1" copy with a flamegraph-first hero ("a vault of receipts you can audit"), one clear focal point, supporting rail of the four surfaces with real finished descriptions. → dim 4, 5, 7, 10.
7. **Flamegraph page rebuild.** Flamegraph is the hero artefact: quiet provenance footnote instead of the yellow "sample data" banner on the artefact itself (04-flamegraph-selected); styled empty state with a real path forward (05); monospaced, copyable trace IDs instead of mid-hash truncation (03); tenant chips instead of plain text. → dim 5, 7, 10.
8. **Benchmark page.** Verify the bars actually render (07-benchmark shows axes + legend + **zero bars** — confirm live in Stage 3 and fix the data mapping if broken); tabular-nums KPIs; teal/ink chart tokens instead of `#0f172a`/`#94a3b8`. → dim 1, 2, 6, 7.
9. **Policy tester.** Keep the DENIED verdict semantics and denylist highlight, re-skin to the token system, and replace the demo payload containing `DROP TABLE sessions;--` (poor trust signal for a policy product — it is sample copy, not product truth). → dim 2, 7, 10.
10. **Responsive pass.** 375 / 768 / 1280 / 1440 with the overflow assertion `document.documentElement.scrollWidth <= window.innerWidth` on every viewport: trace table adapts (stacked cards or contained scroll), chart containers verified, banner controls ≥44px. → dim 6.
11. **A11y pass.** Skip link, `aria-label`s on status pills, teal focus-visible ring token, AA/AAA contrast verification on the teal/ink/paper palette. → dim 8, 9.

## 4. What this audit deliberately does NOT do

- No framework upgrade (recorded decision #2).
- No homogenisation with the other four fleet repos — shared portfolio chrome only, interiors bespoke.
- No deploy action: deployment stays manually paused; all verification is local (`bun run build`, then Stage 3 in the serial slot).
- No `playwright install` ever — the pin bump lands on the cached chromium-1255.

## 5. Sign-off state

Stage 1 complete. Stage 2 implementation begins immediately in this workspace; Stage 3 (serial E2E slot `msg_b9c4aa00-82ab-4d09-b635-baa6f11662f0_1`, unlocks after vox-bench) requires: ports 3000/8080/8000 free before and after, multi-viewport screenshots, before/after PNGs attached to `projects/trace-vault`, task completed via `board tasks complete`.