# Starbase Sheets in one container: the web app and its server (crates/server).
# Built by CI on each release: the site comes from the release's web build (./site) and the server
# program from the server build (./server-bin/<arch>/starsheets-server). The world map is in
# ./map-image, with its licence: `scripts/fetch-map.sh --image map-image` fetches it.
#   docker run -p 8080:8080 -v starsheets:/data ghcr.io/domeshifter/starsheets
FROM mirror.gcr.io/library/debian:13.7-slim
ARG TARGETARCH
# The certificate list: single sign-on (docs/oidc.md) checks the sign-in service's HTTPS against it.
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends ca-certificates libstdc++6 ffmpeg && rm -rf /var/lib/apt/lists/*
RUN useradd -u 1000 -M -s /usr/sbin/nologin starsheets && mkdir -p /data && chown starsheets /data
# The world map of Photos > Places (starsheets/scripts/fetch-map.sh puts it here and checks it), with its
# licence. Before the program and the sites: this layer stays the same for as long as the map does
# (so its folders come along with a fixed time: `COPY map-image/ /`).
COPY map-image/ /
COPY --chmod=755 server-bin/${TARGETARCH}/starsheets-server /usr/local/bin/starsheets-server
COPY site/ /site/
ENV STORE=/data SITE=/site PORT=8080
# glibc arenas: holds memory flat (measured 742 MB vs 1.34 GB at 100k pictures); a MALLOC_ARENA_MAX the user sets still wins.
ENV MALLOC_ARENA_MAX=2
EXPOSE 8080
VOLUME /data
USER starsheets
HEALTHCHECK --interval=60s --timeout=5s CMD ["starsheets-server", "healthcheck"]
CMD ["starsheets-server"]
