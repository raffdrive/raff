# Used by the other tests: a new Postgres in memory with all tables, gone afterwards.
postgres=$(docker run --rm --detach --shm-size 512m --tmpfs /var/lib/postgresql --env POSTGRES_PASSWORD=test \
  --publish 127.0.0.1::5432 postgres:18 -c fsync=off -c max_connections=500)
trap 'docker rm --force "$postgres" >/dev/null' EXIT
timeout 60 bash -c "until docker exec $postgres pg_isready --quiet --host 127.0.0.1; do sleep 0.1; done"
DATABASE_URL="postgres://postgres:test@$(docker port "$postgres" 5432)/postgres"
export DATABASE_URL
cargo sqlx migrate run --source "$(git rev-parse --show-toplevel)/server/db/migrations"
