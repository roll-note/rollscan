# The Rollscan website

[scan.roll-note.com](https://scan.roll-note.com): a presentation of the project, the
documentation with search, the printed parts in 3D, the downloads and the changelog.
Astro with Starlight, built to static files and served by nginx.

## Where the content comes from

The website has almost no content of its own: it shows the repository's files, so that
the two never disagree.

| On the website                | Read from                                                                                                      |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------- |
| The documentation pages       | `docs/*.md`, `hardware/README.md`, `CONTRIBUTING.md`, listed in [`scripts/docs-map.mjs`](scripts/docs-map.mjs) |
| Their pictures                | `docs/images/`, `hardware/images/` (resized at build time)                                                     |
| The parts in 3D               | `hardware/stl/`, and the table "What to print" in `hardware/README.md`                                         |
| The assembled scanner in 3D   | [`public/models/`](public/models/), made from the CAD script (see below)                                       |
| The frame sizes               | `FORMATS` in `src/formats.rs`                                                                                  |
| What has been proven          | The "Status" table in `README.md`                                                                              |
| Platforms and their status    | The table in `docs/installation.md`                                                                            |
| Colours and fonts             | The app's own `ui/tokens.css` and `ui/fonts/`                                                                  |
| Downloads, changelog, roadmap | Forgejo's API: releases and open issues, read at build time                                                    |

[`scripts/sync.mjs`](scripts/sync.mjs) copies the documentation into `src/content/docs/docs/`
before each build (those copies are not committed) and rewrites its links: a link to
another page goes to that page on the website, a link to any other file of the repository
goes to that file on Forgejo. The build stops, naming the file, when:

- a `docs/*.md` is not listed in `scripts/docs-map.mjs` (add it to a group there);
- a link or a picture in the docs points to a file that does not exist;
- a table the website reads (`README.md` "Status", `hardware/README.md` "What to print",
  `docs/installation.md` "Platform") can no longer be found, or an STL file is not in
  "What to print".

So writing the docs does not change: edit them in `docs/`, as Markdown that reads well on
Forgejo, and the website follows.

## Working on it

Node 24 and pnpm (the version is pinned in `package.json`).

```bash
cd site
pnpm install
pnpm dev        # http://localhost:4321/, reloads when a doc changes
pnpm check      # types
pnpm lint       # formatting (pnpm format fixes it)
pnpm build      # dist/, with the search index
pnpm preview    # dist/, served: the search only works here, not in pnpm dev
```

The build reads Forgejo's API, so it needs the network.

### The 3D model of the assembled scanner

After a change to `hardware/cad/film_scanner_parts.py`, regenerate the two models from the
repository root and commit them:

```bash
uv run --no-project --python 3.12 --with cadquery python site/scripts/assembly_glb.py
```

The single parts need nothing: the website reads the STL files in `hardware/stl/`.

## Deploying

The image is built from the repository root, because the website reads files outside
`site/`. On the server, from `site/`:

```bash
docker compose up -d --build
```

It joins the external `websites` network, like the Rollnote sites; point the reverse proxy
at `rollscan-site:8080`. The proxy terminates TLS and sets the security headers.

**Rebuild after each release**: the download page and the changelog are read from Forgejo
when the image is built (Forgejo's API cannot be read from a browser on another site).

## Visits

The project's self-hosted Umami counts page views, the download buttons and the copied
commands. Its script and website id are in [`scripts/analytics.mjs`](scripts/analytics.mjs),
and it only counts visits on `scan.roll-note.com`, not `pnpm dev` or `pnpm preview`. The
reverse proxy's Content Security Policy must allow `https://umami.eliottbidault.fr` in
`script-src` and `connect-src`. What is counted is told to visitors on the
[privacy page](src/pages/privacy.astro): change both together.
