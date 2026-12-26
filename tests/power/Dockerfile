# A small computer in a container: Linux, Postgres and Raff, with a real disk of its own. Killing
# the container is like pulling the plug.
FROM raff-test AS raff

FROM alpine:3.22 AS kernel
RUN echo 'features="base ext4 virtio"' > /tmp/features && apk add --no-cache linux-virt busybox-static && \
    mkinitfs -c /tmp/features -o /boot/initramfs $(ls /lib/modules)

FROM postgres:18 AS computer
COPY --from=raff /usr/local/bin/raff /usr/local/bin/
COPY --from=kernel /bin/busybox.static /usr/local/bin/busybox
COPY start.sh /start.sh
RUN mkdir -p /data

FROM alpine:3.22
RUN apk add --no-cache qemu-system-x86_64 qemu-img e2fsprogs
COPY --from=kernel /boot/vmlinuz-virt /boot/initramfs /computer/
COPY --from=computer / /tmp/root
RUN mke2fs -q -t ext4 -d /tmp/root /computer/root.img 2G && rm -r /tmp/root && \
    mke2fs -q -t ext4 /computer/data.img 20G
COPY switch_on.sh /
CMD ["/switch_on.sh"]
