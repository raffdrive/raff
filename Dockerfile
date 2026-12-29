FROM oven/bun:1.4.0-slim AS web
WORKDIR /web
COPY web/package.json web/bun.lock web/bunfig.toml ./
RUN bun install --frozen-lockfile
COPY web ./
RUN bun --bun run build

# It makes small pictures of photos and films, and turns every usual film and song into one that every
# browser plays. No network, and it writes nothing else.
FROM debian:trixie-slim AS ffmpeg
RUN apt-get update && apt-get install -y --no-install-recommends \
    g++ libc6-dev libx264-dev libzimg-dev make meson nasm pkg-config xz-utils
WORKDIR /build
ADD --checksum=sha256:bf6e056c1260cd0de03bacc41a49c738809750c7c3544ec2629070dc512562b7 https://downloads.videolan.org/pub/videolan/dav1d/1.6.0/dav1d-1.6.0.tar.xz ./
RUN tar xf dav1d-*.tar.xz && cd dav1d-1.6.0 && \
    meson setup out --prefix=/usr --libdir=lib --default-library=static --buildtype=release \
      -Denable_tools=false -Denable_tests=false && \
    ninja -C out install
ADD --checksum=sha256:8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz ./
RUN tar xf ffmpeg-*.tar.xz && cd ffmpeg-8.1.4 && \
    ./configure --disable-everything --disable-autodetect --disable-network --disable-debug \
      --disable-doc --disable-ffplay --enable-gpl \
      --enable-libdav1d --enable-libx264 --enable-libzimg \
      --pkg-config-flags=--static --extra-ldexeflags=-static --extra-libs=-lm \
      --enable-protocol=fd,pipe --enable-encoder=ppm,libx264,aac --enable-muxer=image2pipe,mp4 \
      --enable-demuxer=mov,matroska,avi,mpegts,mpegps,mpegvideo,flv,asf,ogg,dv,mxf,image_psd_pipe \
      --enable-demuxer=mp3,flac,wav,aac,ac3,eac3,dts,amr,aiff,caf,ape,wv \
      --enable-parser=h264,hevc,av1,vp8,vp9,mpeg4video,mpegvideo,mjpeg,h263,vc1,dvd_nav \
      --enable-parser=aac,aac_latm,ac3,dca,flac,mlp,mpegaudio,opus,vorbis \
      --enable-decoder=h264,hevc,libdav1d,vp8,vp9,mpeg4,mpeg1video,mpeg2video,mjpeg,h263,png,psd \
      --enable-decoder=msmpeg4v2,msmpeg4v3,wmv1,wmv2,wmv3,vc1,theora,flv,vp6,vp6f,prores,dnxhd \
      --enable-decoder=dvvideo,svq1,svq3,cinepak,qtrle,rawvideo,ffv1,huffyuv \
      --enable-decoder=aac,aac_latm,ac3,eac3,dca,truehd,mlp,mp2,mp3,vorbis,opus,flac,alac,ape \
      --enable-decoder=wavpack,wmav1,wmav2,wmapro,wmalossless,amrnb,amrwb,adpcm_ms,adpcm_ima_wav \
      --enable-decoder=adpcm_ima_qt,adpcm_swf,nellymoser,pcm_alaw,pcm_mulaw,pcm_u8,pcm_s8 \
      --enable-decoder=pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le \
      --enable-decoder=pcm_f32be,pcm_bluray,pcm_dvd --enable-bsf=extract_extradata \
      --enable-filter=scale,format,xstack,crop,transpose,hflip,vflip,rotate,null,copy,setpts \
      --enable-filter=bwdif,zscale,tonemap,aresample,aformat,anull && \
    make -j"$(nproc)" && strip ffmpeg ffprobe

# Letters and slides need fonts. These have the same widths as the usual ones of Microsoft, and
# letters for nearly every language. The list of them is only used if a folder has the same time as
# when it was made, and an image keeps no parts of a second.
FROM debian:trixie-slim AS fonts
RUN apt-get update && apt-get install -y --no-install-recommends fontconfig \
    fonts-crosextra-caladea fonts-crosextra-carlito fonts-liberation fonts-noto-core && \
    find /usr/share/fonts -type d -exec touch -d @0 {} + && fc-cache -sf && \
    ldd /usr/lib/*/libfontconfig.so.1 | grep -o '/[^ ]*' | sed 's|^/lib|/usr/lib|' | grep -v 'libc\.\|libm\.\|/ld-' | \
      xargs tar chf - -C / /usr/lib/*/libfontconfig.so.1 \
        /etc/fonts /usr/share/fontconfig /usr/share/fonts /var/cache/fontconfig | \
      (mkdir /all && tar xf - -C /all)

# What a text is about, in any language: bekko-embedding-v1-a25m, MIT.
FROM scratch AS meaning
ADD --chmod=444 --checksum=sha256:0048a14dfdc9adc105920810e4faa467ce66b5311f863ebb5e22cf4842e09c3b https://huggingface.co/hotchpotch/bekko-embedding-v1-a25m/resolve/44f0b8af0f487acd0ccf1a7cb7ae7a29a6dfc09c/onnx/model_quint8_avx2_not_recommended.onnx /model.onnx
ADD --chmod=444 --checksum=sha256:8bd47075711f75a143d1b78e01a41cc65c1c591b00d3cfeffc23db07adce1392 https://huggingface.co/hotchpotch/bekko-embedding-v1-a25m/resolve/44f0b8af0f487acd0ccf1a7cb7ae7a29a6dfc09c/tokenizer.json /tokenizer.json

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
COPY --from=ffmpeg /build/ffmpeg-8.1.4/ffmpeg /build/ffmpeg-8.1.4/ffprobe /usr/local/bin/
COPY --from=fonts /all/ /
COPY --from=meaning / /usr/local/share/raff/meaning/
COPY --from=server /usr/local/bin/raff /usr/local/bin/raff-helper /usr/local/bin/
COPY --from=server --chown=nonroot:nonroot /data /data
ENV RAFF__DATA=/data
VOLUME /data
EXPOSE 8480
HEALTHCHECK --interval=30s --start-interval=1s --start-period=60s CMD ["raff", "health"]
CMD ["raff"]
