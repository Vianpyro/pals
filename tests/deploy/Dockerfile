# A stand-in for an ÉTS VM in tests/deploy/run.sh: Ubuntu booted by systemd, what Ansible needs to
# reach it, and nothing the roles are supposed to install. Ansible signs in as the image's ubuntu and
# becomes root, as on a real VM, not as root itself.
ARG UBUNTU=26.04
FROM ubuntu:${UBUNTU}

# Retried as the roles do: a syncing Ubuntu mirror serves lists that disagree with their index
RUN for try in 1 2 3 4 5; do apt-get update && break; [ "$try" = 5 ] && exit 1; sleep 60; done \
    && apt-get install -y --no-install-recommends ca-certificates curl iproute2 python3 sudo systemd systemd-sysv \
    && rm -rf /var/lib/apt/lists/* \
    && echo "ubuntu ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/ubuntu

# --privileged exposes the host's real ttys: a getty here would capture its keyboard
RUN systemctl mask getty@.service

STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
