# The environment that tests SFE and builds its .deb; see docs/packaging.md.
# The package needs at least the library versions of BASE.
ARG BASE=debian:13
FROM ${BASE}
ARG USER_ID=1000
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        binutils build-essential ca-certificates desktop-file-utils dpkg-dev git pkg-config \
        python3 python3-gi rustup \
        libarchive-dev libfontconfig-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libgtk-4-dev \
        libgtksourceview-5-dev libpoppler-glib-dev \
        at-spi2-core bubblewrap dbus-daemon dbus-x11 ffmpeg ffmpegthumbnailer file fontconfig \
        fonts-cantarell fonts-dejavu-core gir1.2-gtk-4.0 gstreamer1.0-gtk4 gstreamer1.0-libav \
        gstreamer1.0-plugins-base gstreamer1.0-plugins-good imagemagick libglib2.0-bin \
        librsvg2-common openssl procps strace xauth xdg-utils xvfb \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup
# Files, because scripts/test-headless.py starts cargo without the caller's environment.
RUN rustup toolchain install 1.99.1 --profile minimal --component clippy,rustfmt \
    && rustup default 1.99.1 \
    && mkdir /.cargo \
    && printf '[build]\nincremental = false\n[profile.dev]\ndebug = false\n' >/.cargo/config.toml \
    && useradd --uid "$USER_ID" --create-home builder
USER builder
ENV CARGO_HOME=/workspace/target/cargo CARGO_TARGET_DIR=/workspace/target
WORKDIR /workspace
