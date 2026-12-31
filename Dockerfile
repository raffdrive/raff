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

# Finds and reads the writing in a picture: PP-OCR of PaddlePaddle, Apache 2.0.
FROM scratch AS letters
ADD --chmod=444 --checksum=sha256:193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8 https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.onnx /lines.onnx
ADD --chmod=444 --checksum=sha256:5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634 https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx /latin.onnx
ADD --chmod=444 --checksum=sha256:ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1 https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml /latin.yml
ADD --chmod=444 --checksum=sha256:799113ebf267fbe742deb99eb36e8d42c9ddc5291ceacf92add41b4d52a59110 https://huggingface.co/PaddlePaddle/arabic_PP-OCRv5_mobile_rec_onnx/resolve/14aaedcd75825982689ecf5cd64ab33ee083215a/inference.onnx /arabic.onnx
ADD --chmod=444 --checksum=sha256:21368419e6c016c31db55d316d59e11c128e1913e6e6fe10287084710043d3a6 https://huggingface.co/PaddlePaddle/arabic_PP-OCRv5_mobile_rec_onnx/resolve/14aaedcd75825982689ecf5cd64ab33ee083215a/inference.yml /arabic.yml
ADD --chmod=444 --checksum=sha256:5371ee1ddaa7983cc62d0818d99e982b6804638c85e4f960d59a574094e172e5 https://huggingface.co/PaddlePaddle/cyrillic_PP-OCRv5_mobile_rec_onnx/resolve/2cef88145434beb8afa9dd82d77d799eb1ad7b29/inference.onnx /cyrillic.onnx
ADD --chmod=444 --checksum=sha256:5c76cc91fa98410178a09f498db10050d0ec1634a660053d3005ab7be581f501 https://huggingface.co/PaddlePaddle/cyrillic_PP-OCRv5_mobile_rec_onnx/resolve/2cef88145434beb8afa9dd82d77d799eb1ad7b29/inference.yml /cyrillic.yml

# Which libraries we use, without our own code. It stays the same until one of them changes.
FROM rust:1.99.0-slim-trixie AS recipe
COPY --from=lukemathwalker/cargo-chef:0.1.78-rust-1.99.0-slim-trixie /usr/local/cargo/bin/cargo-chef /usr/local/cargo/bin/
WORKDIR /raff/server
COPY server ./
RUN cargo chef prepare --recipe-path /recipe.json

# They take most of the time, so they are a step of their own, and a release only compiles our code.
# This step also leaves empty programs with the names of ours. `touch` below, because Cargo compares times
# and would take an empty one for a finished one.
FROM rust:1.99.0-slim-trixie AS libraries
COPY --from=recipe /usr/local/cargo/bin/cargo-chef /usr/local/cargo/bin/
WORKDIR /raff/server
COPY --from=recipe /recipe.json /
RUN cargo chef cook --release --locked --recipe-path /recipe.json --bin raff --bin raff-helper

# Putting this one together takes longer than all the rest of our code. It does not know the version of
# Raff, so most releases do not change it.
FROM libraries AS helper
COPY server/helper/src helper/src
COPY server/helper/tests/files/letter.pdf /
RUN touch helper/src/main.rs && cargo build --release --locked --bin raff-helper && \
    target/release/raff-helper read 500 </letter.pdf | grep --quiet lighthouse

FROM libraries AS server
COPY server ./
COPY --from=web /web/build ../web/build
RUN touch api/src/main.rs && cargo build --release --locked --bin raff
RUN mkdir /data

# Nothing but our programs: no shell, no package manager, not root.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=ffmpeg /build/ffmpeg-8.1.4/ffmpeg /build/ffmpeg-8.1.4/ffprobe /usr/local/bin/
COPY --from=fonts /all/ /
COPY --from=meaning / /usr/local/share/raff/meaning/
COPY --from=letters / /usr/local/share/raff/letters/
COPY --from=helper /raff/server/target/release/raff-helper /usr/local/bin/
COPY --from=server /raff/server/target/release/raff /usr/local/bin/
COPY --from=server --chown=nonroot:nonroot /data /data
ENV RAFF__DATA=/data
VOLUME /data
EXPOSE 8480
HEALTHCHECK --interval=30s --start-interval=1s --start-period=10m CMD ["raff", "health"]
CMD ["raff"]
