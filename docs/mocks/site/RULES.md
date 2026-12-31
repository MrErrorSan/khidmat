# Website rules for Khidmat

The repo's own rules, [.claude/rules/web-design.md](../../../.claude/rules/web-design.md), win where the two differ. This file adds
what this round needs: the competitors as seen on 30 December 2026, and the facts that must stay true.

For everything under the site and mock folders. Read before each round, check the screenshots against it after.

## Decide from the product

- The one idea: **a database runs only after you switch it on, and nothing else does.** Every section starts from that: a
  switch, a running or stopped service, a database list, the tray.
- **The swap test.** Put Laragon's, DBngin's or Docker's name on the page. If it still works, the page is too generic.
- Every colour has a job. **Plum `#7d3c8f` means "on"**: a switch that is on, a service that runs, the one main button. It
  is never the page ground, never a gradient, never a decoration. Green `Running` text appears only inside the app's window.
- One memorable picture per page. Everything around it stays quiet.
- Fewer sections beat filler.

## The competitors' look (checked 30 Dec 2026), not to be repeated

| Site | Its look |
|---|---|
| DBngin | White page, violet-to-blue blur, a purple database cylinder on a tile, dark app window tilted at the right |
| Laragon | White, indigo Inter-like headlines, "Made for Everyone. Loved by Developers.", a row of three big numbers |
| Laravel Herd | Huge black headline over red diagonal light, red pill buttons |
| Docker Desktop | Blue on white with a dotted grid, "#1", screenshot under two buttons |
| XAMPP | Orange on beige-grey, a table of downloads |

So: no cylinder icon as the picture, no violet blur, no indigo, no red, no Docker blue, no headline beside a tilted window.

## Don't, and what to do instead

| Don't | Do |
|---|---|
| Purple page grounds, gradients, glows, glass, grid or star backdrops | A real material or a flat colour with a reason |
| Cream with terracotta; near-black with one neon accent; pale tint with white cards | One strong ground, or plain white with ink |
| Hero, features, stats, FAQ; three equal cards; bento | What is it, will it work for me, how do I get it |
| Fake terminal windows, boxes standing for servers, cylinder diagrams | The real app window (`assets/app/`) |
| Pills, eyebrow labels, 01/02/03, status dots, monospace labels | Plain headings. Monospace only for the text people copy |
| Fade-ins, hover lifts, parallax, bouncing | Motion that shows a service starting or stopping |
| PostgreSQL, MySQL, Redis, Memurai or DBeaver logos, mascots or brand colours | Their names, as text |
| Made-up users, numbers, speed or memory comparisons | Facts in the brief, word for word |

## Words

- Plain and exact, in a developer's own words. Digits for numbers. No em dashes. No "seamless", "effortless", "powerful",
  "built for", "supercharge". No "It's not X, it's Y". No rows of three fragments.
- Buttons say what happens. British spelling, as in the app ("colour", "licence").
- Urdu is real Urdu: خدمت in Noto Nastaliq Urdu, with `lang="ur" dir="rtl"`, and enough line height that nothing is cut.

## True things only

- 0.0.1 is out (30 December 2026) and is a test release. Say so beside the button.
- The setup isn't code-signed. Windows only. Localhost only, with known dev logins.
- Khidmat never starts or stops a service by itself, and quitting leaves services running. No page may suggest that
  quitting stops them.
- Independent of PostgreSQL, Oracle, Redis, Memurai, DBeaver, PHP and Microsoft, and the footer says so.
- Pictures are the real app with its own sample data. The project names in the samples are examples.

## Before showing

- 1280, 1536x730, about 700 and 390 px. Keyboard with visible focus. Reduced motion. No JavaScript.
- Contrast at least 4.5:1 for text, 3:1 for controls. No sideways scroll. No request to any other host. No `#` links that
  go nowhere.
- Read each heading aloud. If a competitor could say it, rewrite it.
