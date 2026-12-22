# syntax=docker/dockerfile:1

# The website, built from the repository root: it reads the docs, the hardware files
# and the brand's tokens from outside site/. Build it with compose (site/compose.yaml), or:
#   docker build -f site/Dockerfile -t rollscan-site .
# from the repository root. What enters the build is listed in Dockerfile.dockerignore.

# Keep the Node major in sync with site/.nvmrc (CI reads it) and package.json engines.
ARG NODE_IMAGE=node:24.22-alpine
# Unprivileged variant: master and workers run as uid 101, listening on 8080.
ARG NGINX_IMAGE=nginxinc/nginx-unprivileged:1.31.7-alpine

# ---------------------------------------------------------------------------
# build: pnpm via corepack, pinned by package.json `packageManager`. The build
# reads the releases and open issues from Forgejo's API, so it needs network.
# ---------------------------------------------------------------------------
FROM ${NODE_IMAGE} AS build
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0
WORKDIR /repo/site

COPY site/package.json site/pnpm-lock.yaml site/.npmrc ./
RUN corepack enable && corepack install
RUN --mount=type=cache,id=rollscan-site-pnpm,target=/pnpm/store \
    pnpm install --frozen-lockfile --store-dir /pnpm/store

COPY . /repo
# Docker can't see that a release or an issue changed, and would reuse the last build. It
# does fetch these again on every build, and builds again when the answer is different.
ADD https://forgejo.eliottbidault.fr/api/v1/repos/RollNote/rollscan/releases?limit=50 /tmp/releases.json
ADD https://forgejo.eliottbidault.fr/api/v1/repos/RollNote/rollscan/issues?state=open&type=issues&limit=50 /tmp/issues.json
RUN pnpm build

# Pre-compress text assets; nginx serves the .gz siblings (gzip_static).
RUN find build -type f -size +1k \
    \( -name '*.js' -o -name '*.css' -o -name '*.html' -o -name '*.svg' -o -name '*.json' \
       -o -name '*.txt' -o -name '*.xml' -o -name '*.stl' -o -name '*.glb' \) \
    -exec gzip -9 -k {} +

# ---------------------------------------------------------------------------
# final: static files only, served by an unprivileged nginx (uid 101) on port
# 8080. Files stay root-owned, so the server cannot modify them.
# ---------------------------------------------------------------------------
FROM ${NGINX_IMAGE} AS final
# The upstream image lags behind Alpine security fixes: apply them at build
# time, then drop back to the image's uid 101.
USER root
RUN apk upgrade --no-cache
USER 101

COPY site/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /repo/site/build /usr/share/nginx/html

EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD wget -q -O /dev/null http://127.0.0.1:8080/health || exit 1
