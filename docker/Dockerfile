# Starbase in one container: Starbase Sheets (with the home screen) at /, Starbase Docs at /docs/,
# Starbase Slides at /slides/, and the file server (starsheets/crates/server) that stores everything
# and serves the sites.
# Assembled by .github/workflows/release.yml; the build context holds
#   server-bin/<arch>/starsheets-server   (Starbase Sheets workflow, artifact starsheets-server)
#   site/                                  (artifact starsheets-web)
#   site/docs/                             (artifact stardocs-web)
#   site/slides/                           (artifact slides-web)
#   map-image/                             (starsheets/scripts/fetch-map.sh --image build/map-image)
#   docker run -d -p 8080:8080 -v starbase:/data ghcr.io/domeshifter/starbase
FROM mirror.gcr.io/library/debian:13.7-slim
ARG TARGETARCH
# The certificate list: single sign-on (starsheets/docs/oidc.md) checks the sign-in service's HTTPS against it.
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends ca-certificates libstdc++6 ffmpeg && rm -rf /var/lib/apt/lists/*
RUN useradd -u 1000 -M -s /usr/sbin/nologin starbase && mkdir -p /data /backups && chown starbase /data /backups
# The world map of Photos > Places (starsheets/scripts/fetch-map.sh puts it here and checks it), with its
# licence. Before the program and the sites: this layer stays the same for as long as the map does
# (so its folders come along with a fixed time: `COPY map-image/ /`).
COPY map-image/ /
COPY --chmod=755 server-bin/${TARGETARCH}/starsheets-server /usr/local/bin/starsheets-server
COPY site/ /site/
ENV STORE=/data SITE=/site PORT=8080 LOCATION="the server"
# glibc arenas: holds memory flat (measured 742 MB vs 1.34 GB at 100k pictures); a MALLOC_ARENA_MAX the user sets still wins.
ENV MALLOC_ARENA_MAX=2
EXPOSE 8080
VOLUME /data
USER starbase
HEALTHCHECK --interval=60s --timeout=5s CMD ["starsheets-server", "healthcheck"]
CMD ["starsheets-server"]
