#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cluster="$PWD/.postgres"
case "${1:-start}" in
  start)
    if [ ! -f "$cluster/PG_VERSION" ]; then
      initdb -D "$cluster" -U fryit --encoding=UTF8 --locale=C --auth-local=trust --auth-host=reject
    fi
    if ! pg_ctl -D "$cluster" status >/dev/null; then
      pg_ctl -D "$cluster" -l "$cluster/server.log" -o "-h '' -k '$cluster' -p 55432" -w start
    fi
    ;;
  stop) pg_ctl -D "$cluster" -w stop ;;
  *) echo "Usage: sh Engine/postgres.sh [start|stop]" >&2
     exit 1 ;;
esac
