#!/bin/sh
# Stands in for the docker command: a container is a directory, a step runs in it on the host.
set -eu
containers="$FAKE_DOCKER_DIR/containers"
mkdir -p "$containers"
echo "$*" >> "$FAKE_DOCKER_DIR/calls"
[ ! -e "$FAKE_DOCKER_DIR/broken" ] || { echo "cannot connect to the daemon" >&2; exit 1; }

action="$1"
shift
case "$action" in
    image | start) ;;
    ps) ls "$containers" ;;
    create)
        mkdir "$containers/c$$"
        echo "c$$"
        ;;
    cp) cp -R "$2" "$containers/${3%%:*}" ;;
    exec)
        cd "$containers/$1"
        shift
        exec "$@"
        ;;
    rm)
        shift 2
        for container in "$@"; do rm -rf "${containers:?}/$container"; done
        ;;
    *) echo "unexpected: $action" >&2; exit 64 ;;
esac
