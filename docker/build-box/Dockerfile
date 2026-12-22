# The image the build box compiles and tests Starbase in (amd64). GitHub's runners do not use it.
#   docker build --build-arg BUILD_JOBS=4 -t starbase-rust-build:<date> docker/build-box
#   docker run --rm starbase-rust-build:<date> build-box-versions     # what is in it
# Written on 2026-12-22 from the container in use until then, whose additions to the official Rust image had been
# installed by hand (card 352). What that container had and this leaves out: caches (trunk, ONNX Runtime, apt lists).
# NOT BUILT YET: nobody has made an image from this recipe so far. Build it under a new name and compare the output of
# build-box-versions with the old container's before using it; then take this line out.
# Keep outside the image, as volumes: the sources and build output, cargo's registry and git folders.
# RUST_VERSION is the one in rust-toolchain.toml: scripts/check-rust-version.py fails when they differ.
ARG RUST_VERSION=1.100.0
FROM mirror.gcr.io/library/rust:${RUST_VERSION}-trixie

# In this order: what egui's desktop programs link to; packaging checks (.desktop files, icons); the Windows
# cross-compiler; readers the server tests compare with (exiftool, ffmpeg); a screen for window tests; gdb for crashes.
RUN apt-get update -qq \
 && apt-get install -y -qq \
      libgtk-3-dev libxkbcommon-dev libwayland-dev libxkbcommon-x11-0 libasound2-dev pkg-config \
      appstream desktop-file-utils file librsvg2-bin \
      gcc-mingw-w64-x86-64 \
      ffmpeg libimage-exiftool-perl \
      xvfb \
      gdb \
 && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown x86_64-pc-windows-gnu \
 && rustup component add clippy rustfmt

# trunk builds the web apps (the same version as TRUNK_VERSION in the workflows).
ARG TRUNK_VERSION=v0.22.2
ARG TRUNK_SHA256=26fca8a9952e46cd7d8b8b9a2e2c1786c090fc14b8e10b6678ab4d0f9f1a385f
RUN curl -sSfL --retry 5 --retry-all-errors -o /tmp/trunk.tar.gz \
      "https://github.com/trunk-rs/trunk/releases/download/${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" \
 && echo "${TRUNK_SHA256}  /tmp/trunk.tar.gz" | sha256sum -c - \
 && tar xzf /tmp/trunk.tar.gz -C /usr/local/bin trunk \
 && rm /tmp/trunk.tar.gz

# twiggy shows what makes a wasm file big. Its build files and downloads stay out of the image.
ARG BUILD_JOBS=2
RUN CARGO_TARGET_DIR=/tmp/twiggy cargo install twiggy --version 0.8.0 --locked --jobs "${BUILD_JOBS}" \
 && rm -rf /tmp/twiggy /usr/local/cargo/registry /usr/local/cargo/git

# The checked-out sources belong to another user than the one in the container.
RUN git config --global --add safe.directory '*'

# One line per tool, to compare two images with diff.
COPY --chmod=755 build-box-versions /usr/local/bin/build-box-versions
CMD ["sleep", "infinity"]
