# The Rollscan website

[scan.roll-note.com](https://scan.roll-note.com): a presentation of the project, the
documentation with search, the printed parts in 3D, the downloads and the changelog.
SvelteKit, built to static files and served by nginx. It looks like the app: the same
greys, blue and fonts (`brand/tokens.css`), flat panels divided by hairlines.

## Where the content comes from

The website has almost no content of its own: it shows the repository's files, so that
the two never disagree.

| On the website                | Read from                                                                                            |
| ----------------------------- | ---------------------------------------------------------------------------------------------------- |
| The documentation pages       | `docs/*.md`, `hardware/README.md`, `CONTRIBUTING.md`, listed in [`docs-map.ts`](src/lib/docs-map.ts) |
| Their pictures                | `docs/images/`, `hardware/images/`, resized to WebP at build time                                    |
| The parts in 3D               | `hardware/stl/`, and the table "What to print" in `hardware/README.md`                               |
| The assembled scanner in 3D   | [`static/models/`](static/models/), made from the CAD script (see below)                             |
| The frame sizes               | `FORMATS` in `src/formats.rs`                                                                        |
| What has been proven          | The "Status" table in `README.md`                                                                    |
| Platforms and their status    | The table in `docs/installation.md`                                                                  |
| Colours and fonts             | The brand's `brand/tokens.css` and `brand/fonts/`                                                    |
| The install scripts           | `packaging/install.sh`, `packaging/windows/install.ps1`, served at `/install.sh` and `/install.ps1`  |
| Downloads, changelog, roadmap | Forgejo's API: releases and open issues, read at build time                                          |

Every page is written to a file when the site is built. The docs are read from the
repository as they are ([`src/lib/server/docs.ts`](src/lib/server/docs.ts)), and their
links rewritten: a link to another page goes to that page on the website, a link to any
other file of the repository goes to that file on Forgejo. The build stops, naming the
file, when:

- a `docs/*.md` is not listed in `src/lib/docs-map.ts` (add it to a group there);
- a link or a picture in the docs points to a file that does not exist, or a link to a
  section points to a heading that is not there;
- a link in the docs is neither to a file nor `http:`, `https:` or `mailto:` (in release
  notes, such a link is shown as plain text instead);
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
pnpm dev        # http://localhost:5173/, a changed doc shows on the next reload
pnpm check      # types
pnpm lint       # formatting (pnpm format fixes it)
pnpm build      # build/, with the search index
pnpm preview    # build/, served: the search only works here, not in pnpm dev
```

The build reads Forgejo's API, so it needs the network. The download page and the home
page offer the newest release that is not a pre-release and has files.

Where things are: `src/routes/` holds the pages (`(docs)/` those with the docs menu),
`src/lib/components/` the bar, the search and the 3D views, `src/lib/server/` what is
read from the repository and from Forgejo, `src/styles/` the tokens and the shared styles.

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

**Rebuild after each release**, and after adding files to one or editing its notes: the
download page, the changelog and the open issues are read from Forgejo when the image is
built (Forgejo's API cannot be read from a browser on another site). The same command does
it, even when nothing changed in the repository: the Dockerfile asks Forgejo for its 50
newest releases and open issues, and builds again when they changed. After a change to an
older one only, run `docker compose build --no-cache` first.

## Visits

The project's self-hosted Umami counts page views, the download buttons and the copied
commands. Its script and website id are in [`src/lib/analytics.ts`](src/lib/analytics.ts),
and it only counts visits on `scan.roll-note.com`, not `pnpm dev` or `pnpm preview`. The
reverse proxy's Content Security Policy must allow `https://umami.eliottbidault.fr` in
`script-src` and `connect-src`. What is counted is told to visitors on the
[privacy page](src/routes/privacy/+page.svelte): change both together.
