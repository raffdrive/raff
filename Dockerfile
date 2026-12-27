FROM oven/bun:1.4.0-slim AS web
WORKDIR /web
COPY web/package.json web/bun.lock web/bunfig.toml ./
RUN bun install --frozen-lockfile
COPY web ./
RUN bun --bun run build

# Only what a small picture needs: it reads the photos of phones and all usual films, and writes one
# picture. No network, no other formats.
FROM debian:trixie-slim AS ffmpeg
RUN apt-get update && apt-get install -y --no-install-recommends \
    gcc libc6-dev make meson nasm pkg-config xz-utils
WORKDIR /build
ADD --checksum=sha256:bf6e056c1260cd0de03bacc41a49c738809750c7c3544ec2629070dc512562b7 https://downloads.videolan.org/pub/videolan/dav1d/1.6.0/dav1d-1.6.0.tar.xz ./
RUN tar xf dav1d-*.tar.xz && cd dav1d-1.6.0 && \
    meson setup out --prefix=/usr --libdir=lib --default-library=static --buildtype=release \
      -Denable_tools=false -Denable_tests=false && \
    ninja -C out install
ADD --checksum=sha256:8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz ./
RUN tar xf ffmpeg-*.tar.xz && cd ffmpeg-8.1.4 && \
    ./configure --disable-everything --disable-autodetect --disable-network --disable-debug \
      --disable-doc --disable-ffprobe --disable-ffplay \
      --enable-libdav1d --pkg-config-flags=--static --extra-ldexeflags=-static \
      --enable-protocol=fd,pipe --enable-encoder=ppm --enable-muxer=image2pipe \
      --enable-demuxer=mov,matroska,avi,mpegts,mpegps,flv,asf,ogg,mp3,flac,image_psd_pipe \
      --enable-parser=h264,hevc,av1,vp8,vp9,mpeg4video,mpegvideo,mjpeg,h263,vc1 \
      --enable-decoder=h264,hevc,libdav1d,vp8,vp9,mpeg4,mpeg1video,mpeg2video,mjpeg,h263,png,psd \
      --enable-decoder=msmpeg4v2,msmpeg4v3,wmv1,wmv2,wmv3,vc1,theora,flv,prores,dnxhd \
      --enable-filter=scale,format,xstack,crop,transpose,hflip,vflip,rotate,null,copy,setpts && \
    make -j"$(nproc)" && strip ffmpeg

FROM rust:1.99.0-slim-trixie AS server
WORKDIR /raff
COPY server server
COPY --from=web /web/build web/build
# The two caches make the second build much faster. They are not part of the result. Cargo only
# compares times, so everything of ours gets a new one: an older version must not reuse a newer one.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/raff/server/target \
    find server web/build -path server/target -prune -o -type f -exec touch {} + && \
    cd server && cargo build --release --locked --bin raff --bin raff-helper && \
    cp target/release/raff target/release/raff-helper /usr/local/bin/
RUN mkdir /data

# Nothing but our programs: no shell, no package manager, not root.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=ffmpeg /build/ffmpeg-8.1.4/ffmpeg /usr/local/bin/
COPY --from=server /usr/local/bin/raff /usr/local/bin/raff-helper /usr/local/bin/
COPY --from=server --chown=nonroot:nonroot /data /data
ENV RAFF__DATA=/data
VOLUME /data
EXPOSE 8480
HEALTHCHECK --interval=30s --start-interval=1s --start-period=60s CMD ["raff", "health"]
CMD ["raff"]
