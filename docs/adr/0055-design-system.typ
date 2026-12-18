#import "../template.typ": adr, arch, ext, mermaid, validation

== ADR-0055 — Design system and motion <adr-0055>

*Status:* proposed. Refines #adr("0037"): the interface targets #ext("wcag")[WCAG 2.2 AA]. Applies #adr("0023"), #adr("0024") and #adr("0030"). \
*See also:* #arch("safe-exam-browser")[Safe Exam Browser]; #adr("0008"), #adr("0011"), #adr("0033"), #adr("0034"), #adr("0038"), #adr("0044"), #adr("0049").

=== Context

The web interface (#adr("0037")) has five components and no styling. The screens to come (question types, the dashboard, the run pipeline, activities) need one visual language before they multiply, or each screen invents its own colours, spacing and motion.

The interface is a working tool. Students spend hours in an editor, often under exam conditions, and staff read tables of runs and grades. It should feel like a developer tool, sober and dense, closer to #ext("vscode")[VS Code] than to playful learning software. Some students work in a dark editor all day and others on bright lab screens, so dark and light are equal themes and neither is derived from the other.

Several constraints are fixed elsewhere:
- The CSP allows scripts and styles from our own origin only, with no `'unsafe-inline'` (#adr("0023")).
- The interface runs in #ext("seb")[Safe Exam Browser], which is Chromium on Windows and WebKit on macOS, on shared lab computers whose local storage is cleared after each session.
- The first page must stay under its size budget, and nothing is loaded from a CDN.
- A run's state comes from the judge (#adr("0030")), and hidden test cases may still be pending when the visible ones pass (#adr("0008"), #adr("0033")).

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A component library (a Svelte UI kit)], [Ready-made widgets.], [Its look, its motion and its weight; styles that may need inline attributes the CSP blocks; a dependency to follow.],
  [Utility CSS (Tailwind)], [Fast to write; a constrained scale.], [A build plugin and a second vocabulary; the design lives in class lists rather than in named tokens.],
  [Own tokens in CSS custom properties, scoped component styles], [No dependency; Svelte already scopes styles; tokens name roles, so both themes share one structure.], [The scale, the components and their checks are the project's to write.],
)

=== Decision

The project uses its own tokens. `packages/ui` exports `tokens.css`, which holds CSS custom properties for colour, type, spacing, radius and motion, under the same names in both themes. Components use roles (`--surface-2`, `--text-2`, `--accent`), never raw values.

*Colour follows 60-30-10, in #ext("oklch")[OKLCH].*
- 60 %: base surfaces (`--surface-0` the canvas, `--surface-1` the editor and main pane).
- 30 %: secondary surfaces and structure (`--surface-2` for sidebars, panels and inputs, `--surface-3` for hover and neutral selection, borders, secondary text).
- 10 %: one accent, blue, for the primary action, focus and selection. At most one accent-filled element per view, so the primary action stands out (the Von Restorff effect).
- Run statuses form a separate semantic layer outside the rule, with success, danger, warning and info families, low in chroma. A verdict maps to a family and an icon, and it is never shown by colour alone. The accent is never green, red or amber.
- Code is the exception to this sobriety. Because it has to be read, each role has a colour of its own, also outside the rule. The roles are keywords, strings, escapes, numbers and constants, functions, types, properties, annotations and macros, and operators (`--code-*`). Variables and punctuation keep the text colour, and comments the secondary one. The palette is the same in the editor and in statements, and a function has one colour where it is defined and where it is called, as far as the grammar of the language tells. These colours only help reading, and nothing is said by them alone.

Tokens are declared for light under `:root`, for dark under `prefers-color-scheme: dark` unless the page is forced to light, and under an explicit `data-theme`. Selectors are used rather than `light-dark()`, which older WebKit versions in SEB lack.

*The theme is a preference of the account.* `accounts.theme` is a `theme_preference` enum (`system`, `light`, `dark`), `NOT NULL`, `system` by default, so it follows a student from one lab computer to the next. `GET /preferences` and `PUT /preferences/theme` act on the session's account only. Signing in and changing the theme set a `theme` cookie. It is not `HttpOnly`, since it holds one of three fixed values and nothing personal. Signing out clears it, so the next student on a shared computer starts on the system theme. A small script from our own origin, loaded in the `head` before the stylesheet, reads the cookie and sets `data-theme` before the first paint. Any other value is ignored.

The interface uses #ext("inter")[Inter] and code uses #ext("jetbrains-mono")[JetBrains Mono], as variable woff2 files subset to Latin and served from our own origin, so that SEB on Windows and on macOS lay text out the same way. Interface text is 13 px, code 13 px and statements 15 px, as wide as their pane, which lets the reader set the line length with the divider. Spacing follows a 4 px grid. Controls are 28 px high; every hit area is at least 24 by 24 px. Changing numbers use tabular figures.

The exercise is a workbench. Where the window is at least 60rem wide and 32rem high, the exercise screen fills it and the page does not scroll. The statement, the code and the results each scroll in their own pane, and the submit button and the latest verdict stay in sight. Elsewhere the panes are stacked and the page scrolls.
- The results sit under the code, folded to a bar that always shows the latest verdict. Submitting opens them at the click, and only the student folds them.
- A pane can take all the room, then give it back, with a button. A keyboard shortcut waits for tests under SEB and on macOS, where Option types characters. A draft that cannot be saved brings the code back.
- The code alone keeps the results beside it, since a submission must show its verdict. Without the statement, width abounds and height is scarce, and the editor stays as tall with the results open. The results start folded to a rail that names the verdict with an icon and a word, and a divider shares the width. The panes then find the results as they were, unless they were opened or folded meanwhile.
- A 21:9 screen has the width for three columns (statement, code, results). This takes a workbench at least 2208 px wide and more than 2.4 times wider than high, and every other screen keeps the results under the code.

An institution may show its name and logo in the header and on sign-in, in a fixed slot. By default P.A.L.S. is shown, as its name alone. Colours, type and motion are never configurable per institution, so every check above holds for every deployment.

The P.A.L.S. brand mark is a white P with a square point on a dark tile (`apps/web/src/public/favicon.svg`). The tile is `text-1` of the light theme, the P `accent-fg` and the point `accent-text` of the dark theme, on a 32-unit grid whose every edge is a whole pixel at 16 and 32 px. One version serves both themes. The blue stays in the point, because a white P on a blue square reads as a parking sign. An accent tile would also compete with the one accent-filled element of a view, so the mark is a favicon (app, demo, documentation site) and never a header logo. It is not configurable per institution. `apps/web/scripts/brand.sh` derives `favicon.ico` and `apple-touch-icon.png` with the pinned Typst, and CI fails when the committed files differ.

Depth comes from surfaces. Elevation is a step on the surface scale with a 1 px border, and only floating layers (menus, popovers, dialogs) get a shadow.

Radii are concentric. A nested element's radius is the outer radius minus the padding minus the border width, never less than half the outer radius and never more than half the element's height. The radius scale stays between 4 and 12 px.

*Motion serves the state.* Only `transform` and `opacity` are animated, with three durations (120, 200, 300 ms). Every animation can be interrupted, and none blocks input. The rules are these:
- *Response.* Input is acknowledged within 100 ms, and content appears within 400 ms or is replaced by a skeleton of its known layout. A run shows its real pipeline steps when it takes longer. No delay or progress is ever simulated.
- *Optimistic updates* only for reversible actions (theme, filters, ordering), rolled back visibly on failure. Never for a submission, a grade, an enrolment or a draft save (#adr("0038")).
- *Changes are made visible.* A value updated in place by passive updates (#adr("0024")) or by a run is highlighted briefly and announced politely to assistive technology. Changing counters roll their digits, and only the final value is exposed to assistive technology. A count of visible tests is always labelled as such.
- *Continuity.* Lists stagger on first render only (at most 12 items, 300 ms in all). Menus and popovers grow from their trigger. A new screen fades in over 120 ms, opacity only, and takes clicks from its first frame. Screens do not use #ext("view-transitions")[view transitions], because while one runs, the browser sends every click to the root element and a quick click would be lost.
- *Peaks.* A short emphasis (at most 3 % of scale, once) marks only a definitive outcome, meaning every case judged, hidden ones included, or a submission confirmed by the server. An assessment ends on a calm receipt that shows what was submitted, when, and its receipt number.
- *Gestures.* Dragging is limited to what can be dragged. Split panes resist past their limits, and toasts and side panels can be flung away. Each has a keyboard or button equivalent. Horizontal strips of test cases snap to items.
- *Reduced motion.* Under `prefers-reduced-motion: reduce`, digits do not roll, lists do not stagger and gestures do not overshoot, and fades last at most 120 ms. This is the only switch, so assessments use the same rules.

*Accessibility target: #ext("wcag")[WCAG 2.2 AA]* in both themes and both SEB engines, including target size (2.5.8), alternatives to dragging (2.5.7) and focus not obscured (2.4.11).

No library is used. Svelte's transitions and motion classes, which use the Web Animations API, and the platform cover all of the above. Templates carry no `style` attribute, because Svelte inserts templates as HTML and the CSP blocks those attributes in production while `vite dev` accepts them.

=== Consequences

- `accounts` gains a column, the API two routes and the contracts `ThemePreference`. This fits the accounts step of #adr("0049").
- Two font files are served beside the bundle, and the Lighthouse budgets count them.
- CI gains checks for the contrast of every declared text and surface pair in both themes, the radius rule on nested pairs, a ban on `style` attributes in templates, an anti-pattern detector for generic interface patterns (`impeccable detect`), axe under the WCAG 2.2 rules in both themes and both engines, reference screenshots per theme and engine, and a reduced-motion pass that expects no running animation.
- A new screen starts from the tokens, and a raw colour or duration in a component is a review finding.

#validation(id: "V-0055")[
  Every declared text and surface pair meets 4.5:1, and every control border and focus ring 3:1, in both themes. axe reports nothing in light and in dark, on Chromium and WebKit. With the account set to dark on a computer whose system is light, the first paint after sign-in is dark, and after sign-out the page follows the system. Under reduced motion, no animation runs after the key interactions. A run whose visible tests pass while hidden cases are pending shows no emphasis. A failed theme change reverts and says so. On a 1280 by 590 window, the exercise screen does not scroll the page, with the results open or two versions of a draft to choose from. The first page stays within its budget.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Feel], [A dense, sober developer tool; dark and light equal], [Long sessions in an editor, under exam conditions], [Interview], [2026-12-09],
  [D2], [Colour], [60-30-10 with one blue accent; statuses in a separate semantic layer, always with icon and label], [The primary action stays distinct; colour is never the only signal], [Interview], [2026-12-09],
  [D3], [Theme storage], [On the account, system by default], [Shared lab computers clear local storage], [Interview], [2026-12-09],
  [D4], [First paint], [`theme` cookie read by a script from our own origin], [No inline script under the CSP], [Red Team], [2026-12-09],
  [D5], [Theme switch], [Selectors, not `light-dark()`], [Older WebKit in SEB], [Red Team], [2026-12-09],
  [D6], [Type], [Inter and JetBrains Mono, self-hosted], [Same layout on both SEB engines; tabular figures], [Interview], [2026-12-09],
  [D7], [Radius], [Outer minus padding minus border, between half the outer radius and half the height], [Concentric corners without near-square or pill shapes], [Interview], [2026-12-09],
  [D8], [Waiting], [Response time first; only real pipeline steps], [An assessment tool must not misstate its state], [Interview], [2026-12-09],
  [D9], [Optimism], [Reversible actions only], [A false "submitted" or "saved" can cost a student their work], [Interview], [2026-12-09],
  [D10], [Peaks], [Definitive outcomes only], [Passing visible tests must not suggest a full grade], [Interview], [2026-12-09],
  [D11], [Playful motion], [Emphasis only at peaks; gestures only on draggable things; snap only on horizontal strips], [Sober by default], [Interview], [2026-12-09],
  [D12], [Assessments], [Reduced motion is the only switch], [One set of rules to test], [Interview], [2026-12-09],
  [D13], [Accessibility], [WCAG 2.2 AA], [Dense targets and gestures fall under 2.5.7 and 2.5.8], [Red Team], [2026-12-09],
  [D14], [Inline styles], [None in templates, checked in CI], [The CSP blocks them in production only], [Red Team], [2026-12-09],
  [D15], [Transitions], [A new screen fades in (opacity, 120 ms); no view transitions; springs inside components], [A running view transition sends every click to the root element, so it blocks input], [Build], [2026-12-10],
  [D16], [Dependencies], [No animation or component library], [Size budget, CSP, fewer packages to audit], [Interview], [2026-12-09],
  [D17], [Exercise screen], [Fills the window; results folded until a submission; one pane can take all the room], [Submitting and the verdict stay in sight; two scroll bars fewer to tell apart], [User request], [2026-12-11],
  [D18], [Results beside the code], [When the code is alone, and on 21:9 screens; under it everywhere else], [Uses the dimension that abounds; three columns are too narrow on a laptop], [Interview], [2026-12-11],
  [D19], [Colours of code], [One per role, nine instead of four; the rest of the interface stays sober], [Code has to be readable, not sober: functions and properties had no colour], [User request], [2026-12-11],
  [D20], [Brand mark], [White P and blue point on a dark tile; favicon only, the same for every institution], [A white P on blue reads as a parking sign; an accent tile would compete with the primary action], [Interview], [2026-12-17],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    T[1 Tokens, fonts, token tests] --> M[3 Motion primitives]
    T --> C[2 CI checks]
    P[4 Theme preference: column, routes, cookie] --> S[5 Theme script and toggle]
    T --> S
    M --> V[6 Five screens]
    S --> V
    V --> E[7 End-to-end: axe, screenshots, reduced motion]
  ",
  document-context: true,
  width: 100%,
)

+ `tokens.css` in both themes, the two fonts, the contrast and radius tests.
+ The CI checks: no `style` attribute in templates, the anti-pattern detector.
+ Motion primitives: rolling digits, stagger, change highlight, reduced-motion handling.
+ The theme preference: enum, column, contract, routes and cookie.
+ The theme script and the toggle in the header.
+ Sign-in, catalog, results, exercise and the application shell, one at a time.
+ End-to-end checks in both themes and both engines.
