CREATE TABLE IF NOT EXISTS account (
    id uuid PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS radio_station (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL
);

-- radio station : owner
-- N : M
CREATE TABLE IF NOT EXISTS radio_station_owner (
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (station_id, account_id)
);

-- radio station : domain
-- 1 : N
CREATE TABLE IF NOT EXISTS radio_station_domain (
    domain_name text NOT NULL,
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (domain_name)
);

CREATE TABLE IF NOT EXISTS domain_verification_automatic (
    domain_name text NOT NULL REFERENCES radio_station_domain (domain_name) ON DELETE CASCADE,
    authentication_code text NOT NULL,
    last_check_at uuid NOT NULL,
    last_successful_check_at uuid NOT NULL,
    PRIMARY KEY (domain_name)
);

CREATE TABLE IF NOT EXISTS domain_verification_manual (
    domain_name text NOT NULL REFERENCES radio_station_domain (domain_name) ON DELETE CASCADE,
    verified_at uuid NOT NULL,
    PRIMARY KEY (domain_name)
);

-- radio station : link
-- N : M
CREATE TABLE IF NOT EXISTS radio_station_link (
    url text NOT NULL,
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (url, station_id)
);

CREATE TABLE IF NOT EXISTS radio_show (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL,
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE
);

-- radio show : owner
-- N : M
CREATE TABLE IF NOT EXISTS radio_show_owner (
    show_id uuid NOT NULL REFERENCES radio_show (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, account_id)
);

-- radio show : link
-- N : M
CREATE TABLE IF NOT EXISTS radio_show_link (
    url text NOT NULL,
    show_id uuid NOT NULL REFERENCES radio_show (id) ON DELETE CASCADE,
    PRIMARY KEY (url, show_id)
);

CREATE TABLE IF NOT EXISTS playlist (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL,
    description text NOT NULL,
    public boolean NOT NULL,
    created_at bigint NOT NULL,
    last_modified_at bigint NOT NULL,
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE
);

-- playlest : broadcast
-- 1 : 1
CREATE TABLE IF NOT EXISTS playlist_broadcast (
    playlist_id uuid PRIMARY KEY REFERENCES playlist (id) ON DELETE CASCADE,
    start bigint NOT NULL,
    duration bigint NOT NULL
);

-- playlist : owner
-- N : M
CREATE TABLE IF NOT EXISTS playlist_owner (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, account_id)
);

-- playlist : item
-- 1 : N
CREATE TABLE IF NOT EXISTS playlist_item (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, playlist_position)
);

-- playlist : queue item
-- 1 : N
CREATE TABLE IF NOT EXISTS playlist_queue_item (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, playlist_position)
);

CREATE TABLE IF NOT EXISTS dj (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL
);

-- dj : owner
-- N : M
CREATE TABLE IF NOT EXISTS dj_owner (
    dj_id uuid NOT NULL REFERENCES dj (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (dj_id, account_id)
);

-- dj : link
-- N : M
CREATE TABLE IF NOT EXISTS dj_link (
    url text NOT NULL,
    dj_id uuid NOT NULL REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (url, dj_id)
);

-- radio station : dj
-- N : M
CREATE TABLE IF NOT EXISTS radio_station_dj (
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (station_id, dj_id)
);

-- radio show : dj
-- N : M
CREATE TABLE IF NOT EXISTS radio_show_dj (
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, dj_id)
);

-- playlist : dj
-- N : M
CREATE TABLE IF NOT EXISTS playlist_dj (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, dj_id)
);
