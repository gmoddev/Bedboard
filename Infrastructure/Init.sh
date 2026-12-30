#!/bin/sh
# Executed once by the PostgreSQL image on a new volume.
set -eu
export APP_PASSWORD="$(cat /run/secrets/pg_app)"
psql --set=ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
\getenv AppPassword APP_PASSWORD
SET log_statement = 'none';
SET log_min_error_statement = 'panic';
CREATE ROLE gateway LOGIN PASSWORD :'AppPassword';
REVOKE ALL ON DATABASE bedboard FROM PUBLIC;
GRANT CONNECT ON DATABASE bedboard TO gateway;
CREATE SCHEMA bedboard AUTHORIZATION gateway;
ALTER ROLE gateway IN DATABASE bedboard SET search_path = bedboard;
SQL
unset APP_PASSWORD
