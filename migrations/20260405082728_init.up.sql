CREATE TABLE account (
    id uuid PRIMARY KEY
);

CREATE TABLE radio_station (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL,
    CONSTRAINT slug_not_empty CHECK (btrim(slug) <> '')
);

-- radio station : member
-- N : M
CREATE TABLE radio_station_member (
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    account_id uuid REFERENCES account (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('owner', 'editor', 'reader')),
    PRIMARY KEY (station_id, account_id)
);

-- radio station : domain
-- 1 : N
CREATE TABLE radio_station_domain (
    domain_name text,
    station_id uuid NOT NULL REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (domain_name)
);

-- radio station : link
-- N : M
CREATE TABLE radio_station_link (
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    url text,
    PRIMARY KEY (station_id, url)
);

CREATE TABLE radio_show (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL,
    CONSTRAINT slug_not_empty CHECK (btrim(slug) <> '')
);

-- radio show : radio station
-- N : M
CREATE TABLE radio_show_station (
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    station_id uuid REFERENCES radio_station (id) ON DELETE CASCADE,
    PRIMARY KEY (show_id, station_id)
);

-- radio show : member
-- N : M
CREATE TABLE radio_show_member (
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    account_id uuid REFERENCES account (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('owner', 'editor', 'reader')),
    PRIMARY KEY (show_id, account_id)
);

-- radio show : link
-- N : M
CREATE TABLE radio_show_link (
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    url text,
    PRIMARY KEY (show_id, url)
);

CREATE TABLE playlist (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL,
    fingerprint text NOT NULL,
    created_at timestamp with time zone NOT NULL,
    last_modified_at timestamp with time zone NOT NULL,
    CONSTRAINT slug_not_empty CHECK (btrim(slug) <> '')
);

-- playlist : show
-- N : M
CREATE TABLE playlist_show (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    show_id uuid REFERENCES radio_show (id) ON DELETE CASCADE,
    PRIMARY KEY (playlist_id, show_id)
);

-- playlist : planned broadcast
-- 1 : 0..1
CREATE TABLE playlist_planned_broadcast (
    playlist_id uuid PRIMARY KEY REFERENCES playlist (id) ON DELETE CASCADE,
    start timestamp with time zone NOT NULL,
    station_id uuid REFERENCES radio_station (id) ON DELETE SET NULL,
    duration_ms bigint NOT NULL
);

-- playlist : member
-- N : M
CREATE TABLE playlist_member (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    account_id uuid REFERENCES account (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('owner', 'editor', 'reader')),
    PRIMARY KEY (playlist_id, account_id)
);

-- the PK starts with playlist_id, so lookups by account (list by owner) need their own index
CREATE INDEX playlist_member_account_idx ON playlist_member (account_id);

-- playlist : item
-- 1 : N
-- `item_id` is the client-generated identity of the item and survives
-- reordering; `playlist_position` is ordering data only.
CREATE TABLE playlist_item (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    item_id uuid,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, item_id),
    CONSTRAINT playlist_item_content_id_matches CHECK (content ->> 'id' = item_id::text)
);

CREATE INDEX playlist_item_order_idx ON playlist_item (playlist_id, playlist_position);

-- playlist : queue item
-- 1 : N
-- Queue items have the same identity/order split as playlist items.
CREATE TABLE playlist_queue_item (
    playlist_id uuid REFERENCES playlist (id) ON DELETE CASCADE,
    item_id uuid,
    playlist_position integer NOT NULL,
    content jsonb NOT NULL,
    PRIMARY KEY (playlist_id, item_id),
    CONSTRAINT playlist_queue_item_content_id_matches CHECK (content ->> 'id' = item_id::text)
);

CREATE INDEX playlist_queue_item_order_idx ON playlist_queue_item (playlist_id, playlist_position);

CREATE TABLE dj (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    slug text UNIQUE,
    description text NOT NULL,
    public boolean NOT NULL,
    CONSTRAINT slug_not_empty CHECK (btrim(slug) <> '')
);

-- dj : member
-- N : M
CREATE TABLE dj_member (
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    account_id uuid REFERENCES account (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('owner', 'editor', 'reader')),
    PRIMARY KEY (dj_id, account_id)
);

-- dj : link
-- N : M
CREATE TABLE dj_link (
    dj_id uuid REFERENCES dj (id) ON DELETE CASCADE,
    url text,
    PRIMARY KEY (dj_id, url)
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
