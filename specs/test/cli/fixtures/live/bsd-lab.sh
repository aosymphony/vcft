#!/usr/bin/env bash
# THE FREEBSD LAB of vcft's live scenario jail-live: a REAL FreeBSD VM
# (the project's official VM image, cloud-init) in the user's own libvirt
# session (qemu:///session) on THIS host — never on an estate node's
# services — its ssh on 127.0.0.1:<port> only, and one jail configured in
# it from FreeBSD's own base system (/etc/jail.conf.d/ao-live.conf).
#
#   bsd-lab.sh up      download the image (once), define and start the VM,
#                      configure the jail; print the variables of jail-live
#   bsd-lab.sh down    stop and undefine the VM (the disk stays)
#   bsd-lab.sh env     the variables jail-live reads
#
# Where: AO_LAB_DIR (default ~/.local/share/ao-lab/vcft): the image, the
# VM's disk (a qcow2 over the image), the seed ISO, the lab's ssh key (0600)
# and the ssh config jail-live copies into its own HOME.
# FREEBSD_VERSION (default 14.5), AO_LAB_BSD_PORT (default 2222).
set -euo pipefail
lab="${AO_LAB_DIR:-$HOME/.local/share/ao-lab/vcft}"
ver="${FREEBSD_VERSION:-14.5}"
port="${AO_LAB_BSD_PORT:-2222}"
vm="ao-lab-freebsd"
img="FreeBSD-${ver}-RELEASE-amd64-BASIC-CLOUDINIT-ufs.qcow2"
url="https://download.freebsd.org/releases/VM-IMAGES/${ver}-RELEASE/amd64/Latest/${img}.xz"
conn="qemu:///session"
ssh_lab() { ssh -F "$lab/ssh_config" bsd-lab "$@"; }

env_out() {
    printf 'export AO_VCFT_JAIL_LIVE=1\nexport AO_VCFT_JAIL_TARGET=jail://root@bsd-lab\nexport AO_VCFT_JAIL_SSH_CONFIG=%s\nexport AO_VCFT_JAIL_NAME=ao-live\n' "$lab/ssh_config"
}

up() {
    mkdir -p "$lab"
    command -v virt-install > /dev/null || { echo "bsd-lab: virt-install is needed" >&2; exit 1; }
    command -v genisoimage > /dev/null || command -v xorriso > /dev/null || { echo "bsd-lab: genisoimage or xorriso is needed" >&2; exit 1; }
    [ -s "$lab/id_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -C ao-lab -f "$lab/id_ed25519"
    cat > "$lab/ssh_config" <<CFG
Host bsd-lab
    HostName 127.0.0.1
    Port $port
    User root
    IdentityFile $lab/id_ed25519
    IdentitiesOnly yes
    StrictHostKeyChecking accept-new
    UserKnownHostsFile $lab/known_hosts
    BatchMode yes
    ConnectTimeout 10
CFG
    chmod 600 "$lab/ssh_config"
    if [ ! -s "$lab/$img" ]; then
        curl -fL --retry 3 -o "$lab/$img.xz" "$url"
        xz -d "$lab/$img.xz"
    fi
    if ! virsh -c "$conn" dominfo "$vm" > /dev/null 2>&1; then
        qemu-img create -q -f qcow2 -F qcow2 -b "$lab/$img" "$lab/$vm.qcow2" 12G
        local key; key="$(cat "$lab/id_ed25519.pub")"
        mkdir -p "$lab/seed"
        printf 'instance-id: %s\nlocal-hostname: bsd-lab\n' "$vm" > "$lab/seed/meta-data"
        # root by key alone (the lab's), sshd on; nuageinit (FreeBSD's cloud-init)
        cat > "$lab/seed/user-data" <<UD
#cloud-config
ssh_authorized_keys:
  - $key
runcmd:
  - mkdir -p -m 700 /root/.ssh
  - echo "$key" > /root/.ssh/authorized_keys
  - chmod 600 /root/.ssh/authorized_keys
  - sysrc sshd_enable=YES
  - sed -i '' 's/^#*PermitRootLogin.*/PermitRootLogin prohibit-password/' /etc/ssh/sshd_config
  - service sshd restart
UD
        if command -v genisoimage > /dev/null; then
            genisoimage -quiet -output "$lab/seed.iso" -volid cidata -joliet -rock "$lab/seed/user-data" "$lab/seed/meta-data"
        else
            xorriso -as mkisofs -quiet -output "$lab/seed.iso" -volid cidata -joliet -rock "$lab/seed/user-data" "$lab/seed/meta-data"
        fi
        virt-install --connect "$conn" --name "$vm" --memory 2048 --vcpus 2 --osinfo freebsd14.0 \
            --import --disk "path=$lab/$vm.qcow2,bus=virtio" --disk "path=$lab/seed.iso,device=cdrom" \
            --network none --graphics none --noautoconsole \
            --qemu-commandline="-netdev user,id=lab0,hostfwd=tcp:127.0.0.1:${port}-:22 -device virtio-net-pci,netdev=lab0,addr=0x10" > /dev/null
    else
        virsh -c "$conn" start "$vm" > /dev/null 2>&1 || true
    fi
    for _ in $(seq 120); do ssh_lab true 2> /dev/null && break; sleep 5; done
    ssh_lab true || { echo "bsd-lab: the VM's ssh did not answer on 127.0.0.1:$port in 10 min" >&2; exit 1; }
    # the jail: FreeBSD's own base system of the VM's release, from the project
    ssh_lab sh -s "$ver" <<'JAIL'
set -e
ver="$1"; root=/usr/local/jails/ao-live
if [ ! -x "$root/bin/sh" ]; then
    mkdir -p "$root"
    fetch -q -o /tmp/base.txz "https://download.freebsd.org/releases/amd64/${ver}-RELEASE/base.txz"
    tar -xf /tmp/base.txz -C "$root"; rm -f /tmp/base.txz
    cp /etc/resolv.conf "$root/etc/"
fi
mkdir -p /etc/jail.conf.d
# jail(8) reads /etc/jail.conf alone (rc.d/jail adds jail.conf.d): the
# include makes `jail -e` and `jail -c ao-live` see the lab's jail
grep -qs 'jail.conf.d' /etc/jail.conf || printf '.include "/etc/jail.conf.d/*.conf";\n' >> /etc/jail.conf
cat > /etc/jail.conf.d/ao-live.conf <<CONF
ao-live {
    path = "$root";
    host.hostname = "ao-live";
    ip4 = inherit;
    exec.start = "/bin/sh /etc/rc";
    exec.stop = "/bin/sh /etc/rc.shutdown jail";
    exec.consolelog = "/var/log/jail_ao-live_console.log";
    exec.clean;
    mount.devfs;
    persist;
}
CONF
sysrc jail_enable=NO > /dev/null
jail -r ao-live 2> /dev/null || true
JAIL
    env_out
}

case "${1:-}" in
    up) up ;;
    down) virsh -c "$conn" destroy "$vm" > /dev/null 2>&1 || true; virsh -c "$conn" undefine "$vm" > /dev/null 2>&1 || true ;;
    env) env_out ;;
    *) sed -n '2,17p' "$0"; exit 2 ;;
esac
