# The page

The page of flow is in `web/`: a Vite application in TypeScript 7, with React and its compiler, TanStack Router and
Query, on the hooks that orval writes from the contract. Its stack is [Hangar](https://github.com/4thlabs/hangar)'s,
and so are its rules, which this file gives in short. Why flow serves a page, and what it may read, is in "The page" of
[the design](workflow-format.md#the-page).

## Work on it

You need Node 24 and `cargo quoll`, at the tag of the quoll that the contract uses:

```bash
cargo install --git https://github.com/4thlabs/quoll --tag v0.18.0 quoll-cli --locked
npm ci --prefix web
cargo quoll dev
```

`cargo quoll dev` writes the OpenAPI document of `Page` and orval's hooks, starts a flow with `web/dev.toml`, then Vite,
which serves the page at <http://localhost:5173> and sends `/api` to that flow. It listens on 4171, beside a flow on 4170,
reads the workflows of this repository, and starts no run. A change of a crate starts it again, and a change of the
contract writes the hooks again.

| Command | What it does |
| --- | --- |
| `cargo quoll dev` | flow, orval and Vite, each run again as its sources change |
| `cargo quoll build` | the OpenAPI document, orval's TypeScript, then `tsc` and Vite's build, in `web/dist` |
| `npm test --prefix web` | the tests, Vitest once |
| `npm run lint --prefix web` | oxlint with the types, then ESLint, warnings as errors, once orval's TypeScript is written |
| `npm run format --prefix web` | Prettier, which `format:check` checks |

The CI runs the same, in its job `web`. flow serves the build when its settings say `page = "web/dist"`.

## Its layout

```
web/src/
  main.tsx, page.ts, router.ts   the wiring: the query client, the router, the providers
  styles.css                     the palette, dark only, and the variables of the drawing
  assets/                        flow's icon: the favicon, and the head of the frame
  routes/                        one file per route, its page; its tests beside it
  routes/__root.tsx              the frame: the sidebar, with flow's icon and name, and the menu, from its list `sections`
  modules/<name>/
    api/                         the options of the reads
    components/                  the pieces that the pages are made of
    helpers/                     plain functions, with no React, tested without rendering
  modules/common/                what two modules or more share; ui/ is shadcn's, as its CLI writes it, its sidebar too
  libs/api/                      orval's hooks, the fetch they call, the query client; mock/, orval's MSW handlers
  mock/                          what the tests run the page on
web/messages/en.json             every word, which Paraglide compiles into src/paraglide/
```

Written by a tool, and not committed: `web/openapi.json`, `src/libs/api/generated*.ts`, `src/paraglide/` and
`src/routeTree.gen.ts`.

## The rules

- **No `any`, and no cast where the type can be narrowed.** What the server sends is typed by the contract. What comes
  from elsewhere, as the search of the URL, is checked before use.
- **A component reads with `useQuery`, on the options of its module's `api/`.** orval's `use*` hooks stay in
  `#libs/api`: ESLint refuses them elsewhere.
- **A module imports only `common`, `#libs/`, `#paraglide/` and itself.** The routes compose the modules. Every import
  names its module, with no `..` segment.
- **A module's `helpers/` are pure**: no React, no component, no TanStack. The layout of a workflow is one.
- **Every word is a message of `messages/en.json`**, read with `m`, from `#paraglide/messages.js`. Its id is
  `<module>_<group>_<message>`.
- **A section of the page adds its entry to the menu**: one line in `sections`, in `__root.tsx`, with its route, its
  lucide icon and its word. The entry is active on its page and on every page under it.
- **No component writes a colour.** The palette is in `src/styles.css`, and the drawing of a workflow takes its
  `--graph-*` variables: a component names a token of the theme, as `text-primary` or `var(--graph-way)`, never a colour
  of Tailwind's palette, a hex or an oklch. The page is dark only, whatever the mode of the system: one palette, in
  `:root`, and the variant `dark:` of shadcn's classes always applies, as does React Flow's `color-scheme`. The icon's
  colour is the primary's, written again in the `<style>` of its SVG, which a favicon reads without the page's CSS. The
  breakpoints of `styles.css` are in px, not rem: `md` is 768 px to agree with shadcn's `useIsMobile`, below which the
  sidebar is a sheet, and both change together; the others follow it in px, as Tailwind sorts its breakpoints only when
  they share a unit.
- **The React compiler is on**: no `useMemo`, `useCallback` or `memo` for speed, and render is pure.
- **Blank lines** after a multi-line statement, after the declarations, and before a `return` that is not alone.
  `npm run lint:fix --prefix web` writes them, and Prettier sorts the imports.
- **A test answers the page's calls at the network**, with orval's handlers through `network.use(...)`. A call that no
  handler answers fails it.
