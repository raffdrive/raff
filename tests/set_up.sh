# Used by the other tests.
is_ready() { # <address>
  timeout 60 bash -c "until curl -sf '$1/readyz' >/dev/null; do sleep 0.05; done"
}
set_up() { # <address> <code from the log>: Sam is the first admin. Prints the cookie
  curl -sf -o /dev/null -c - "$1/api/setup" -H "Origin: $1" --json \
    "{\"code\":\"$2\",\"name\":\"Sam\",\"email\":\"sam@example.com\",\"password\":\"correct horse\"}" |
    awk '$6 ~ /raff/ { print $6 "=" $7 }'
}
add_shared() { # <address> <cookie>: a shared drive
  curl -sf -o /dev/null "$1/api/admin/drives" -H "Cookie: $2" -H "Origin: $1" --json '{"name":"Shared"}'
}
