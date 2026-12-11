#!/usr/bin/env bash
# usage: forge.sh METHOD PATH [JSON]
m=$1; p=$2; d=${3:-}
args=(-sS -X "$m" -H "Authorization: Bearer $FORGE_TESTBED_TOKEN" -H 'Accept: application/json' -H 'Content-Type: application/json' -w '\nHTTP %{http_code}\n')
[ -n "$d" ] && args+=(-d "$d")
curl "${args[@]}" "https://forge.laravel.com/api$p"
