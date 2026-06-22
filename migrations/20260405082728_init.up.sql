CREATE TABLE account (
    id uuid PRIMARY KEY
);

CREATE TABLE radio_station (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL
);

-- radio station : owner
-- N : M
CREATE TABLE radio_station_owner (
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (station_id, account_id)
);

-- radio station : domain
-- 1 : N
CREATE TABLE radio_station_domain (
    domain_name text NOT NULL,
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (domain_name)
);

CREATE TABLE domain_verification_automatic (
    domain_name text NOT NULL REFERENCES radio_station_domain (domain_name) ON DELETE CASCADE,
    authentication_code text NOT NULL,
    last_check_at uuid NOT NULL,
    last_successful_check_at uuid NOT NULL,
    PRIMARY KEY (domain_name)
);

CREATE TABLE domain_verification_manual (
    domain_name text NOT NULL REFERENCES radio_station_domain (domain_name) ON DELETE CASCADE,
    verified_at uuid NOT NULL,
    PRIMARY KEY (domain_name)
);

-- radio station : link
-- N : M
CREATE TABLE radio_station_link (
    url text NOT NULL,
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (url, station_id)
);

CREATE TABLE radio_show (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL,
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    public boolean NOT NULL
);

-- radio show : owner
-- N : M
CREATE TABLE radio_show_owner (
    show_id uuid NOT NULL REFERENCES radio_show (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, account_id)
);

-- radio show : link
-- N : M
CREATE TABLE radio_show_link (
    url text NOT NULL,
    show_id uuid NOT NULL REFERENCES radio_show (id) ON DELETE CASCADE,
    PRIMARY KEY (url, show_id)
);

CREATE TABLE playlist (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL,
    description text NOT NULL,
    public boolean NOT NULL,
    created_at timestamp with time zone NOT NULL,
    last_modified_at timestamp with time zone NOT NULL
);

-- playlist : show
-- N : M
CREATE TABLE playlist_show (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, show_id)
);

-- playlist : broadcast
-- 1 : N
CREATE TABLE playlist_broadcast (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    start timestamp with time zone NOT NULL,
    duration timestamp with time zone NOT NULL,
    PRIMARY KEY (playlist_id, start)
);

-- playlist : owner
-- N : M
CREATE TABLE playlist_owner (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, account_id)
);

-- playlist : item
-- 1 : N
CREATE TABLE playlist_item (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, playlist_position)
);

-- playlist : queue item
-- 1 : N
CREATE TABLE playlist_queue_item (
    playlist_id uuid NOT NULL REFERENCES playlist (id) ON DELETE CASCADE,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, playlist_position)
);

CREATE TABLE dj (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text NOT NULL UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL
);

-- dj : owner
-- N : M
CREATE TABLE dj_owner (
    dj_id uuid NOT NULL REFERENCES dj (id) ON DELETE CASCADE,
    account_id uuid NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    PRIMARY KEY (dj_id, account_id)
);

-- dj : link
-- N : M
CREATE TABLE dj_link (
    url text NOT NULL,
    dj_id uuid NOT NULL REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (url, dj_id)
);

-- radio station : dj
-- N : M
CREATE TABLE radio_station_dj (
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (station_id, dj_id)
);

-- radio show : dj
-- N : M
CREATE TABLE radio_show_dj (
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, dj_id)
);

-- playlist : dj
-- N : M
CREATE TABLE playlist_dj (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, dj_id)
);
