#!/bin/sh
# switch_on.sh [full-disk]
# A disk keeps new bytes in its own memory until it is told to confirm them. After a power cut they
# are gone. Here every start gets a new layer, and QEMU only writes down what is in it when it is
# told to confirm. So nothing survives that Raff and Postgres did not wait for.
cd /computer
number=$(ls | grep -c layer)
below=data.img format=raw
[ "$number" = 0 ] || { below=$((number - 1)).layer format=qcow2; }
qemu-img create -q -f qcow2 -b "$below" -F "$format" "$number.layer"
exec qemu-system-x86_64 -accel kvm -cpu host -smp 2 -m 1024 -nographic -no-reboot \
  -kernel vmlinuz-virt -initrd initramfs \
  -append "root=/dev/vda rootfstype=ext4 ro modules=ext4,virtio_net init=/start.sh console=ttyS0 quiet panic=-1 $1" \
  -drive file=root.img,if=virtio,format=raw,readonly=on \
  -drive "file=$number.layer,if=virtio,format=qcow2,cache=writeback" \
  -nic user,model=virtio-net-pci,hostfwd=tcp::8480-:8480
