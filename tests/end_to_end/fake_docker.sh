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
    container) # inspect --format FORMAT CONTAINER
        [ -d "$containers/$4" ] || { echo "no such container" >&2; exit 1; }
        echo true
        ;;
    ps) ls "$containers" ;;
    create)
        if [ -e "$FAKE_DOCKER_DIR/refuse-once" ]; then
            rm "$FAKE_DOCKER_DIR/refuse-once"
            echo "daemon is restarting" >&2
            exit 1
        fi
        mkdir "$containers/c$$"
        echo "c$$"
        ;;
    cp) cp -R "$2" "$containers/${3%%:*}" ;;
    exec)
        cd "$containers/$1"
        shift
        # Real docker carries stderr in a separate stream and loses its order. Here it is
        # kept out of the log completely, so a step has to join the streams itself.
        exec "$@" 2> "$FAKE_DOCKER_DIR/exec-stderr"
        ;;
    rm)
        shift 2
        for container in "$@"; do rm -rf "${containers:?}/$container"; done
        ;;
    *) echo "unexpected: $action" >&2; exit 64 ;;
esac
