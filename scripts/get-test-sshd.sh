#!/bin/sh
# A real OpenSSH server for the SSH tests, without installing it (decision #231):
# Ubuntu's packages are downloaded (no sudo, no system service) and unpacked into
# target/test-tools/sshd. The tests find it there by themselves and start it as
# the user on 127.0.0.1, only while they run. Run once; again to update.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
dest="$root/target/test-tools/sshd"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

cd "$work"
apt-get download openssh-server openssh-sftp-server
mkdir -p "$dest"
for package in ./*.deb; do
  dpkg -x "$package" "$dest"
done
"$dest/usr/sbin/sshd" -V 2>&1 | head -n 1
echo "sshd for the tests: $dest/usr/sbin/sshd"
