---
paths:
  - "site/**"
  - "docs/mocks/**"
---

# Web and mock design rules: Khidmat

For the website, page mocks and app-window mocks. Read this before the first draft, and check the screenshots against it
afterwards. A page can avoid every item on a ban list and still say nothing, so the product comes first.

## This product

- **The one idea:** a database runs only after you switch it on. Every section starts from that: a switch, a running or stopped service, a
  database list, the tray.
- **Colour:** plum `#7d3c8f` (`#d2a4e2` on dark) means "on" and marks the one main button. It is flat, never a gradient and never the
  page's ground, because a violet page is the best-known AI look.
- **Competitors' look to avoid:** DBngin (violet blur, database cylinder on a tile), Laragon (indigo, big numbers), Laravel Herd (red light,
  black headline), Docker Desktop (blue, dotted grid). Use their names for the swap test.
- **Audience:** web developers on Windows. They are technical, but the page still shows before it tells.
- PostgreSQL, MySQL, Redis, Memurai and DBeaver appear as text only, without their logos or colours.
- **Pictures:** real screenshots with sample data (`khidmat.exe --ui-state <name>`), never the real databases of anyone's PC. Sample names are
  made up and neutral.
- **Must stay true:** local use only, on 127.0.0.1, with development logins. Say plainly what isn't released yet. No memory or speed
  comparisons without a measurement.
- App-window strings come from [UI-SPEC](../../docs/superpowers/specs/ui/UI-SPEC.md).

## How the work goes

1. **Idea first.** Write the one idea, the real copy (from the README) and the colours with their reasons before any HTML.
2. **References as pictures.** Look at real product sites as screenshots. Pick one per round and write down what you take from it.
   Name the page this kind of product always gets, and its obvious opposite. Rule out both.
3. **Mocks before anything goes live,** in `docs/mocks/`: 2 to 4 variants that differ in idea and composition, not in colour.
   This includes small changes to a live page.
4. **Look at the render** at 1280 and 390 px: top, middle and end. Have a fresh agent list faults with their place. Fix them, look
   again, at most 3 rounds, and keep the best round, which isn't always the last.
5. **Agents find faults; the owner picks.** Never report that a design is good because an AI judged it so.
6. **Check your own reasons.** Every design reason you state must be visible in the page.
7. **Liking an idea isn't approval of its look.** Ask "Is this look final?" before building, and ask again before publishing.

## Craft comes first

These are what designers mark down most, ahead of any "AI look".

- One idea per screen. Cut words before you shrink space.
- One spacing scale: tight inside a group, generous between groups, more space above a heading than below it.
- One short paragraph per section at most. Detail goes to a help page or a native `<details>`.
- Text contrast at least 4.5:1, measured, also over pictures. Lines no longer than about 65 characters.
- The phone page is composed for the phone. Nothing is clipped, and every control works by touch.
- Edges and joins meet exactly. Zoom in and check: small gaps look cheap.
- Everything is visible without JavaScript and with reduced motion.

## Show, don't tell

Visitors skim. Each section is a picture that explains itself, a short heading and a line or two. Use the real app's screenshot,
a real photo or a proper render. Avoid flat vector scenes, plain white boxes, and heading, text, heading, text.
**A story told by scrolling** suits a product that changes something over time: problem first, then the fix, one change per step on a
pinned picture. The visitor moves the page; it never moves by itself, and nobody lands in an empty stretch. Otherwise a real
screenshot, a live control or a worked example explains more.
The setup download comes first and biggest. Terminal commands sit behind a link.

## Signs of an AI-made page

| Don't | Do |
|---|---|
| A small label above headings; 01 / 02 / 03; pills, badges, status dots | Just the heading. If it then says nothing, rewrite it |
| Typed arrows on links and buttons; "Get started", "Learn more" | Say what happens: "Download for Windows" |
| Facts strung together with middle dots; monospace for labels, sizes or dates | A sentence. Monospace only for text people copy |
| Gradients, gradient text, glows, blobs, glass, grid or star backdrops | Flat colour with a reason, or a picture of the real thing |
| Reflex grounds: cream with terracotta or a serif, tinted near-black (`#0B0B0B`), a flat vivid hero | A ground taken from the product. Plain white or black is fine when chosen |
| Hairlines and square corners everywhere; or one radius and soft shadow on everything | Space first. A line only between rows of data. Windows 8 px, their controls 4 px |
| Hard offset shadows, sticker badges, tilted cards, a coloured bar on one side of a box | Flat, or the one real shadow of a window |
| Equal cards in a row, bento grids, cards inside cards, icon beside every feature | One large example and a plain list |
| Hero, logos, features, stats, testimonials, pricing, FAQ | What is it, will it work for me, how do I get it |
| Inter, Roboto, Geist, Poppins, Space Grotesk, Instrument Serif, Fraunces and whatever replaces them | A face with a reason tied to this product, written in the brief |
| One coloured or italic word in a headline; giant statistics; very tight headline tracking | Size and weight; the number inside a sentence; the font's own spacing |
| Fade-ins, hover lifts, bouncing, parallax, `transition: all` | Motion only where it shows the product doing something |
| Fake window dots, placeholder bars, invented screenshots, generated images | Real screenshots with real words |

## Words

- Plain and specific, as in the README. Every number, name and claim traces to the README or the code. If it doesn't, delete it.
- Not: elevate, unlock, seamless, effortless, powerful, supercharge, next-level. Nor their replacements: honest, quietly, simply,
  thoughtful, "just works".
- No "not X, it's Y", and don't hide it as "rather than" or "instead of". Say the positive fact alone. No em dashes.
- **The swap test:** put a competitor's name in the headline. If it's still true, rewrite it.
- No invented users, ratings, reviews or logos, on the page or in structured data. Say what isn't ready.

## App-window mocks

- If the screen exists, use its real screenshot. Mock only what changes, light and dark.
- Windows 11 values: Segoe UI Variable in Regular and Semibold, 14/20 body, nothing under 12, sentence case. Corners 8 px on windows
  and 4 px on controls. Title bar 32 px high. Mica only on the base layer; blur only on menus and flyouts.
- Accent only for the main action, the selection and the on-state. Colour is never the only sign of a state.
- Show the thing the user came to change. No KPI cards, charts, slogans, "last synced" notes or a tag on every row.
- Write one data set first and draw every screen from it, with one real moment: something selected, on, busy or failed.
- Errors say what happened and what to do next. Settings apply at once, with no Save button.
- Native cards in settings and the small mark on the selected navigation item are correct here. The web table doesn't ban them.

## Before showing or publishing

- **Cover the logo.** Could it be another product's page?
- **Skim it fast** without reading paragraphs. Is it clear what the app does and how to get it?
- 1280 and 390 px, keyboard with visible focus, no JavaScript, reduced motion, no dead links.
- No trackers and no third-party requests. Fonts are served from the site, with their licence.
- Search the source for `→`, `↗`, `·`, `—`, `background-clip: text`, `transition: all`, `infinite` and banned faces. A hit means
  "look", and no hits doesn't mean the page is good.
