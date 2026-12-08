#!/usr/bin/env bash
# Test SSH server (real OpenSSH) in Docker, only reachable from this computer.
#   scripts/dev-sshd.sh start   start it and print what to type into "Add SSH host"
#   scripts/dev-sshd.sh stop    remove it and its test key
# Image: https://docs.linuxserver.io/images/docker-openssh-server/
set -euo pipefail

readonly IMAGE="lscr.io/linuxserver/openssh-server:latest"
readonly NAME="aterminal-dev-sshd"
readonly PORT=2222
readonly TEST_USER="dev"
readonly KEY_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/aterminal-dev-sshd"
readonly KEY="$KEY_DIR/id_ed25519"

start() {
  mkdir -p "$KEY_DIR"
  chmod 700 "$KEY_DIR"
  [[ -f "$KEY" ]] || ssh-keygen -q -t ed25519 -N "" -C "$NAME" -f "$KEY"
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker run -d --name "$NAME" \
    -p "127.0.0.1:$PORT:2222" \
    -e "USER_NAME=$TEST_USER" \
    -e "PUBLIC_KEY=$(cat "$KEY.pub")" \
    "$IMAGE" >/dev/null
  echo "Host: 127.0.0.1   Port: $PORT   User: $TEST_USER"
  echo "Key file: $KEY"
  echo "Connection drop: docker stop $NAME   and back: docker start $NAME"
}

stop() {
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  rm -f "$KEY" "$KEY.pub"
}

command -v docker >/dev/null || { echo "Docker is not installed." >&2; exit 1; }
case "${1:-}" in
  start) start ;;
  stop) stop ;;
  *) echo "Usage: $0 start|stop" >&2; exit 2 ;;
esac
