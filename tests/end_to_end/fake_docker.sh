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
    ps)
        for container in $(ls "$containers"); do
            matches=yes
            for argument in "$@"; do
                case "$argument" in
                    label=*) grep -qxF -- "${argument#label=}" "$FAKE_DOCKER_DIR/labels-$container" || matches= ;;
                esac
            done
            [ -z "$matches" ] || echo "$container"
        done
        ;;
    create)
        if [ -e "$FAKE_DOCKER_DIR/refuse-once" ]; then
            rm "$FAKE_DOCKER_DIR/refuse-once"
            echo "daemon is restarting" >&2
            exit 1
        fi
        while [ "$1" != sleep ]; do
            [ "$1" != --label ] || echo "$2" >> "$FAKE_DOCKER_DIR/labels-c$$"
            shift
        done
        mkdir "$containers/c$$"
        echo "c$$"
        ;;
    cp)
        if [ "$1" = --quiet ]; then
            tar -x -f - --strip-components 1 -C "$containers/${3%%:*}"
        else
            path="$containers/${1%%:*}/${1#*:/workspace/}"
            tar -c -C "$(dirname "$path")" "$(basename "$path")"
        fi
        ;;
    exec)
        cd "$containers/$1"
        shift
        # Real docker carries stderr in a separate stream and loses its order. Here it is
        # kept out of the log completely, so a step has to join the streams itself.
        exec "$@" 2> "$FAKE_DOCKER_DIR/exec-stderr"
        ;;
    rm)
        shift 2
        if [ -e "$FAKE_DOCKER_DIR/removes-slowly" ]; then
            if mkdir "$FAKE_DOCKER_DIR/removing" 2> /dev/null; then
                (sleep 8; rm -rf "${containers:?}/$1") > /dev/null 2>&1 &
            fi
            echo "removal of container $1 is already in progress" >&2
            exit 1
        fi
        for container in "$@"; do rm -rf "${containers:?}/$container"; done
        ;;
    *) echo "unexpected: $action" >&2; exit 64 ;;
esac
