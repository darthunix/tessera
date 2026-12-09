#!/bin/bash
# Make a container of Greengage's CI image ready for the job greengage of
# ci.yml; run as root inside it:
#   DEV_UID=... DEV_GID=... CARGO_HOME=... RUSTUP_HOME=... WORKSPACE=... \
#     [GREENGAGE_TARBALL=...] greengage-container.sh
# The user gpadmin gets the runner's UID and GID, as it writes the mounted
# workspace and the Rust cache, a key that ssh to this host accepts, as
# the cluster's tools need, and the core unpacked to its prefix: the
# image's own, or the one GREENGAGE_TARBALL names. Its login
# shell starts in the workspace, with the runner's Rust toolchain, the
# core's environment and, once it is made, the demo cluster's. The
# image's own scripts give gpadmin a UID of their choosing, so this one
# follows the setup of a container in Greengage's CLAUDE.md instead.
set -euo pipefail
: "${DEV_UID:?}" "${DEV_GID:?}" "${CARGO_HOME:?}" "${RUSTUP_HOME:?}" "${WORKSPACE:?}"
GPHOME=/usr/local/greengage-db-devel
DEMO=/home/gpadmin/gpdb_src/gpAux/gpdemo

getent group "$DEV_GID" >/dev/null || groupadd -g "$DEV_GID" gpadmin
# No password, but not a locked account, which sshd refuses without PAM.
useradd -o -M -u "$DEV_UID" -g "$DEV_GID" -d /home/gpadmin -s /bin/bash -p '*' gpadmin
chown "$DEV_UID:$DEV_GID" /home/gpadmin
chown -R "$DEV_UID:$DEV_GID" "$DEMO"

mkdir -p "$GPHOME"
tar -xzf "${GREENGAGE_TARBALL:-/home/gpadmin/bin_gpdb/bin_gpdb.tar.gz}" -C "$GPHOME"
chown -R "$DEV_UID:$DEV_GID" "$GPHOME"

cat > /home/gpadmin/.bash_profile <<PROFILE
export LANG=en_US.UTF-8
export CARGO_HOME=$CARGO_HOME RUSTUP_HOME=$RUSTUP_HOME
export PATH=$CARGO_HOME/bin:\$PATH
export PGDATABASE=postgres
source $GPHOME/greengage_path.sh
if [ -f $DEMO/gpdemo-env.sh ]; then
	source $DEMO/gpdemo-env.sh
fi
cd $WORKSPACE
PROFILE
chown "$DEV_UID:$DEV_GID" /home/gpadmin/.bash_profile

ssh-keygen -A
/usr/sbin/sshd
sudo -u gpadmin -H bash -se <<'SSH'
set -euo pipefail
umask 077
mkdir -p ~/.ssh
ssh-keygen -q -t rsa -N '' -f ~/.ssh/id_rsa
cat ~/.ssh/id_rsa.pub >> ~/.ssh/authorized_keys
for key in /etc/ssh/ssh_host_*_key.pub; do
	printf 'localhost,0.0.0.0,%s %s\n' "$(hostname)" "$(cut -d' ' -f1,2 "$key")"
done >> ~/.ssh/known_hosts
ssh -o BatchMode=yes "$(hostname)" true
ssh -o BatchMode=yes localhost true
SSH
