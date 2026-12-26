#!/bin/sh
# The first program of the small computer.
export PATH=/usr/local/bin:/usr/lib/postgresql/18/bin:/usr/bin:/bin:/usr/sbin:/sbin
mount -t proc proc /proc 2>/dev/null
mount -t sysfs sys /sys 2>/dev/null
mount -t devtmpfs dev /dev 2>/dev/null
mkdir -p /dev/shm
for folder in /dev/shm /tmp /run; do mount -t tmpfs none "$folder"; done
busybox ip link set lo up
busybox ip link set eth0 up
busybox ip addr add 10.0.2.15/24 dev eth0
busybox ip route add default via 10.0.2.2
mount -t ext4 /dev/vdb /data || { echo "BAD the disk cannot be used any more"; sleep 1000; }
if [ ! -f /data/ready ]; then
  mkdir -p /data/postgres /data/raff && chown postgres /data/postgres
  gosu postgres initdb -D /data/postgres --auth trust --locale-provider=builtin --locale=C.UTF-8 >/dev/null && touch /data/ready && sync
fi
# Like Docker: whatever ends starts again.
while true; do gosu postgres postgres -D /data/postgres -k /tmp >/dev/null 2>&1; sleep 0.2; done &
export RAFF__DATABASE__URL=postgres://postgres@127.0.0.1/postgres RAFF__DATA=/data/raff RAFF__STORAGE__KEEP_FREE_MB=0
if grep -q full-disk /proc/cmdline; then
  # Something else on this computer needs every last byte, again and again.
  while sleep 3; do
    fallocate -l $(($(stat -f -c '%f * %S' /data))) /data/other 2>/dev/null
    cat /dev/zero >/data/rest 2>/dev/null
    echo "the disk is full: $(df --output=avail /data | tail -1) free"
    sleep 1.5
    rm -f /data/other /data/rest
  done &
fi
until pg_isready -q -h 127.0.0.1; do sleep 0.1; done
[ ! -d /data/raff/files ] || raff check # every byte, after every power cut
while true; do raff; sleep 0.2; done
