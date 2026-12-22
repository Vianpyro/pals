# The web interface as static files (spec D8, D22). npm runs only in the build stage, which holds no
# secret or credential: a compromised package that ran there could steal nothing. Only dist/ leaves it.
# Built and attested by .github/workflows/images.yml from the repository root.
# Node: same version as .devcontainer/Dockerfile; Renovate updates both (tests/policy/pins.sh).
FROM node:26.13.0-alpine@sha256:8996bb5821d62a8fd9bb27c1cb07462f3fdce6e47d640c6a881ead0b064ce216 AS build
WORKDIR /src

# Manifests first: the install layer is reused until a dependency changes
COPY package.json package-lock.json .npmrc ./
COPY apps/web/package.json apps/web/
COPY packages/contracts/package.json packages/contracts/
COPY packages/ui/package.json packages/ui/
RUN npm ci && npm audit signatures

COPY packages/contracts/bindings packages/contracts/bindings
COPY packages/ui packages/ui
COPY apps/web apps/web
# The demo checks its comparisons against the judge on the same cases
COPY apps/judge/tests/compare.json apps/judge/tests/
# detect: generic interface patterns (ADR-0055), offline and without telemetry, as its script sets
RUN npm run check --workspaces --if-present \
    && npm run detect -w apps/web \
    && npm test --workspaces --if-present \
    && npm run build -w apps/web \
    && npm run budget -w apps/web \
    && rm -r apps/web/dist/.vite

# The page with no server, for GitHub Pages (_docs.yml), after the checks above. Only built
# with --target demo; the examples stay out of the production image.
FROM build AS demo-build
COPY examples/content examples/content
RUN npm run build:demo -w apps/web

FROM scratch AS demo
COPY --from=demo-build /src/apps/web/dist-demo /

# Nothing runs from this image: the nginx role copies /srv/web onto the web VMs, where nginx serves it
FROM scratch
COPY --from=build /src/apps/web/dist /srv/web
