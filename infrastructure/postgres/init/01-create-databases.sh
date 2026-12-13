#!/bin/sh
set -eu

create_role_and_db() {
    db_name="$1"
    db_user="$2"
    db_pass="$3"

    psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<-EOSQL
        DO \$\$
        BEGIN
            IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = '${db_user}') THEN
                CREATE ROLE ${db_user} LOGIN PASSWORD '${db_pass}';
            END IF;
        END
        \$\$;
EOSQL

    if ! psql -tAc "SELECT 1 FROM pg_database WHERE datname='${db_name}'" --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" | grep -q 1; then
        psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" -c "CREATE DATABASE ${db_name} OWNER ${db_user};"
    fi

    psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "${db_name}" <<-EOSQL
        CREATE EXTENSION IF NOT EXISTS pgcrypto;
        REVOKE ALL ON SCHEMA public FROM PUBLIC;
        GRANT ALL ON SCHEMA public TO ${db_user};
EOSQL
}

create_role_and_db "${IDENTITY_DB_NAME:-identity_db}" "${IDENTITY_DB_USER:-auth_service}" "${IDENTITY_DB_PASSWORD:-change_me_identity_db}"
create_role_and_db "${COMMUNITY_DB_NAME:-community_db}" "${COMMUNITY_DB_USER:-community_service}" "${COMMUNITY_DB_PASSWORD:-change_me_community_db}"
create_role_and_db "${MESSAGING_DB_NAME:-messaging_db}" "${MESSAGING_DB_USER:-chat_service}" "${MESSAGING_DB_PASSWORD:-change_me_messaging_db}"
