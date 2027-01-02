//! Deterministic fingerprints of a playlist's syncable content.
//!
//! This is a port of the web client's `playlistFingerprint`
//! (`src/lib/schema/fingerprint.ts` in `playlist-thing/playlist-thing`), so the
//! client and the API compute the same value for the same playlist and can use
//! it to decide whether their copies are in sync.
//!
//! The fingerprint is a SHA-256 hash of canonical JSON:
//!
//! - object keys are sorted recursively,
//! - array order is preserved (so item/queue order matters),
//! - local-only fields and timestamps are excluded, but item ids are included.
//!
//! The show and DJ relation sets are not part of the playlist document
//! fingerprint. Each relation has its own [`relation_fingerprint`], computed
//! over the sorted UUID strings.
//!
//! Keep this module in sync with the client implementation whenever the
//! playlist schema changes.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Write as _;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::schema::playlist::{
    AirBreak, AirBreakWithBackgroundMusic, BasePlaylistItem, PlannedBroadcast, PlaylistItem,
    PlaylistRead, PlaylistWrite, Song, SongMetadata,
};

/// The parts of a playlist that contribute to its fingerprint.
///
/// Local-only metadata (the playlist id, timestamps and sync state) is
/// deliberately absent. Item ids are included as part of the item documents.
pub struct FingerprintContent<'a> {
    pub name: &'a str,
    pub slug: Option<&'a str>,
    pub description: &'a str,
    pub public: bool,
    pub planned_broadcast: Option<&'a PlannedBroadcast>,
    pub items: &'a [PlaylistItem],
    pub queue: &'a [PlaylistItem],
}

impl<'a> From<&'a PlaylistRead> for FingerprintContent<'a> {
    fn from(playlist: &'a PlaylistRead) -> Self {
        Self {
            name: &playlist.name,
            slug: playlist.slug.as_deref(),
            description: &playlist.description,
            public: playlist.public,
            planned_broadcast: playlist.planned_broadcast.as_ref(),
            items: &playlist.items,
            queue: &playlist.queue,
        }
    }
}

impl<'a> From<&'a PlaylistWrite> for FingerprintContent<'a> {
    fn from(playlist: &'a PlaylistWrite) -> Self {
        Self {
            name: &playlist.name,
            slug: playlist.slug.as_deref(),
            description: &playlist.description,
            public: playlist.public,
            planned_broadcast: playlist.planned_broadcast.as_ref(),
            items: &playlist.items,
            queue: &playlist.queue,
        }
    }
}

impl PlaylistRead {
    /// Returns this playlist's syncable-content fingerprint.
    ///
    /// Identical to [`playlist_fingerprint`] with `FingerprintContent::from(self)`.
    pub fn fingerprint(&self) -> String {
        playlist_fingerprint(&self.into())
    }
}

impl PlaylistWrite {
    /// Returns this playlist's syncable-content fingerprint.
    pub fn fingerprint(&self) -> String {
        playlist_fingerprint(&self.into())
    }
}

/// Computes the deterministic SHA-256 fingerprint of a playlist's syncable
/// content.
///
/// The result is a 64-character lowercase hexadecimal string, identical to the
/// web client's `playlistFingerprint`.
pub fn playlist_fingerprint(content: &FingerprintContent<'_>) -> String {
    let json = canonical_json(&normalize(content));
    sha256_hex(json.as_bytes())
}

/// Computes the deterministic fingerprint of a playlist relation set (shows or
/// DJs).
///
/// The set is unordered, so ids are sorted (by UTF-16 code units, matching the
/// web client's JavaScript string comparison) before hashing the canonical JSON
/// array of UUID strings.
pub fn relation_fingerprint(ids: &[Uuid]) -> String {
    let json = canonical_json(&sorted_uuid_values(ids));
    sha256_hex(json.as_bytes())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();

    let mut fingerprint = String::with_capacity(64);
    for byte in digest.as_slice() {
        write!(&mut fingerprint, "{byte:02x}").expect("writing to a String cannot fail");
    }
    fingerprint
}

fn normalize(content: &FingerprintContent<'_>) -> Value {
    let mut root = Map::new();

    root.insert("name".to_string(), Value::String(content.name.to_string()));
    root.insert(
        "slug".to_string(),
        Value::String(content.slug.unwrap_or_default().to_string()),
    );
    root.insert(
        "description".to_string(),
        Value::String(content.description.to_string()),
    );
    root.insert("public".to_string(), Value::Bool(content.public));
    root.insert(
        "plannedBroadcast".to_string(),
        match content.planned_broadcast {
            Some(broadcast) => planned_broadcast_value(broadcast),
            None => Value::Null,
        },
    );
    root.insert(
        "items".to_string(),
        Value::Array(content.items.iter().map(playlist_item_value).collect()),
    );
    root.insert(
        "queue".to_string(),
        Value::Array(content.queue.iter().map(playlist_item_value).collect()),
    );

    Value::Object(root)
}

fn planned_broadcast_value(broadcast: &PlannedBroadcast) -> Value {
    let mut value = Map::new();
    value.insert(
        "start".to_string(),
        Value::from(broadcast.start.as_millisecond()),
    );
    value.insert(
        "stationId".to_string(),
        match broadcast.station_id {
            Some(station_id) => Value::String(station_id.to_string()),
            None => Value::Null,
        },
    );
    value.insert("durationMs".to_string(), Value::from(broadcast.duration_ms));
    Value::Object(value)
}

fn sorted_uuid_values(ids: &[Uuid]) -> Value {
    let mut ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    ids.sort_by(|a, b| compare_utf16(a, b));
    Value::Array(ids.into_iter().map(Value::String).collect())
}

fn playlist_item_value(item: &PlaylistItem) -> Value {
    let mut value = match item {
        PlaylistItem::Song(song) => song_value(song),
        PlaylistItem::AirBreak(air_break) => air_break_value(air_break),
        PlaylistItem::AirBreakWithBackgroundMusic(air_break_with_background_music) => {
            air_break_with_background_music_value(air_break_with_background_music)
        }
    };

    // The JS union discriminator is `tag`; the Rust enum only carries it at
    // the type level, so it has to be added explicitly.
    value.insert(
        "tag".to_string(),
        Value::String(
            match item {
                PlaylistItem::Song(_) => "Song",
                PlaylistItem::AirBreak(_) => "AirBreak",
                PlaylistItem::AirBreakWithBackgroundMusic(_) => "AirBreakWithBackgroundMusic",
            }
            .to_string(),
        ),
    );

    Value::Object(value)
}

fn song_value(song: &Song) -> Map<String, Value> {
    let mut value = base_playlist_item_value(&song.base);
    value.insert("content".to_string(), song_metadata_value(&song.content));
    value
}

fn air_break_value(air_break: &AirBreak) -> Map<String, Value> {
    base_playlist_item_value(&air_break.base)
}

fn air_break_with_background_music_value(
    air_break: &AirBreakWithBackgroundMusic,
) -> Map<String, Value> {
    let mut value = base_playlist_item_value(&air_break.base);
    value.insert(
        "content".to_string(),
        song_metadata_value(&air_break.content),
    );
    value
}

fn base_playlist_item_value(base: &BasePlaylistItem) -> Map<String, Value> {
    let mut value = Map::new();
    value.insert("id".to_string(), Value::String(base.id.to_string()));
    value.insert("durationMs".to_string(), Value::from(base.duration_ms));
    value.insert(
        "internalNotes".to_string(),
        Value::String(base.internal_notes.clone()),
    );
    value.insert(
        "publicNotes".to_string(),
        Value::String(base.public_notes.clone()),
    );
    value.insert(
        "startOffsetMs".to_string(),
        match base.start_offset_ms {
            Some(offset) => Value::from(offset),
            None => Value::Null,
        },
    );
    value
}

fn song_metadata_value(metadata: &SongMetadata) -> Value {
    let mut value = Map::new();
    value.insert("artist".to_string(), Value::String(metadata.artist.clone()));
    value.insert("title".to_string(), Value::String(metadata.title.clone()));
    value.insert("album".to_string(), Value::String(metadata.album.clone()));
    value.insert(
        "released".to_string(),
        Value::String(metadata.released.clone()),
    );
    value.insert("label".to_string(), Value::String(metadata.label.clone()));
    value.insert(
        "attributes".to_string(),
        Value::Object(attribute_values(&metadata.attributes)),
    );
    Value::Object(value)
}

fn attribute_values(attributes: &HashMap<String, String>) -> Map<String, Value> {
    attributes
        .iter()
        .map(|(key, value)| (key.clone(), Value::String(value.clone())))
        .collect()
}

/// Serializes a JSON value the same way `JSON.stringify` does after the JS
/// client's `canonicalize` pass: no insignificant whitespace, recursively
/// sorted object keys and preserved array order.
fn canonical_json(value: &Value) -> String {
    let mut output = String::new();
    write_canonical_json(value, &mut output);
    output
}

fn write_canonical_json(value: &Value, output: &mut String) {
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(true) => output.push_str("true"),
        Value::Bool(false) => output.push_str("false"),
        Value::Number(number) => {
            output.push_str(&number.to_string());
        }
        Value::String(string) => {
            output.push_str(
                &serde_json::to_string(string).expect("serializing a string cannot fail"),
            );
        }
        Value::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_canonical_json(value, output);
            }
            output.push(']');
        }
        Value::Object(object) => {
            let mut entries: Vec<(&String, &Value)> = object.iter().collect();
            entries.sort_by(|(a, _), (b, _)| compare_utf16(a, b));

            output.push('{');
            for (index, (key, value)) in entries.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push_str(
                    &serde_json::to_string(key).expect("serializing an object key cannot fail"),
                );
                output.push(':');
                write_canonical_json(value, output);
            }
            output.push('}');
        }
    }
}

/// Compares strings by UTF-16 code units, matching the web client's use of
/// JavaScript string comparison (`<` and `Array.prototype.sort`).
fn compare_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{PlaylistAccess, Timestamp};

    fn timestamp(ms: i64) -> Timestamp {
        jiff::Timestamp::from_millisecond(ms).unwrap().into()
    }

    fn broadcast(start_ms: i64, station_id: Option<Uuid>) -> PlannedBroadcast {
        PlannedBroadcast {
            start: timestamp(start_ms),
            station_id,
            duration_ms: 3_600_000,
        }
    }

    fn song_metadata(attributes: &[(&str, &str)]) -> SongMetadata {
        SongMetadata {
            artist: "Kate Bush".to_string(),
            title: "Cloudbusting".to_string(),
            album: "Hounds of Love".to_string(),
            released: "1985".to_string(),
            label: "EMI".to_string(),
            attributes: attributes
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    fn base(id: &str, duration_ms: i64, internal_notes: &str) -> BasePlaylistItem {
        BasePlaylistItem {
            id: Uuid::parse_str(id).unwrap(),
            duration_ms,
            internal_notes: internal_notes.to_string(),
            public_notes: String::new(),
            start_offset_ms: None,
        }
    }

    const EXAMPLE_PLAYLIST_ID: &str = "416556a8-98b0-4ffc-9b5f-62cc591c37ad";
    const SONG_ITEM_ID: &str = "c04f43bc-8806-40b5-86a8-78cd04551a6b";
    const AIR_BREAK_ITEM_ID: &str = "47ee66b3-8eb4-4184-8675-43fd6390c5a1";
    const QUEUE_AIR_BREAK_ITEM_ID: &str = "144d6107-0f66-4d2a-afe3-2eb5ec0281c2";
    const CHANGED_PLAYLIST_ID: &str = "ce212462-f1f5-4c81-9005-d9ba7c50eb51";
    const CHANGED_ITEM_ID: &str = "b2b4c327-229b-4f2a-8b7c-f9b4e6ffe208";
    const SET_BROADCAST_STATION_ID: &str = "44daba3e-ec07-4c6a-9da1-1d6ba00026fc";
    const SET_SHOW_ID_1: &str = "63beb14c-e453-4684-9dce-a77d9af478b8";
    const SET_SHOW_ID_2: &str = "2dc8f259-d5a6-4390-9b47-cf82c2d8be6c";

    /// The content fixture from the web client's `examples.ts`. Ids that
    /// contribute to the fingerprint, including item ids, match the web fixture
    /// so the cross-client hash remains meaningful.
    fn example_playlist() -> PlaylistRead {
        PlaylistRead {
            id: Uuid::parse_str(EXAMPLE_PLAYLIST_ID).unwrap(),
            access: PlaylistAccess::Owner,
            name: "Test Playlist".to_string(),
            slug: Some("test-playlist".to_string()),
            description: "A test playlist".to_string(),
            public: true,
            planned_broadcast: Some(broadcast(
                1_234_567_890,
                Some(Uuid::parse_str("c2cb2819-6a7f-43ca-9ebe-8e38781bf079").unwrap()),
            )),
            created_at: timestamp(1_234_567_890),
            last_modified_at: timestamp(1_234_567_890),
            items: vec![
                PlaylistItem::Song(Song {
                    base: base(SONG_ITEM_ID, 240_000, "Great track"),
                    content: song_metadata(&[]),
                }),
                PlaylistItem::AirBreak(AirBreak {
                    base: base(AIR_BREAK_ITEM_ID, 90_000, ""),
                }),
            ],
            queue: Vec::new(),
            show_ids: vec![Uuid::parse_str("c11e083e-773d-43fe-be2a-162310928c01").unwrap()],
            show_ids_fingerprint: String::new(),
            dj_ids: vec![Uuid::parse_str("6ceea514-1b68-41ee-b9ab-4f0a0e4089c8").unwrap()],
            dj_ids_fingerprint: String::new(),
            fingerprint: String::new(),
        }
    }

    #[test]
    fn matches_the_web_client_example() {
        assert_eq!(
            example_playlist().fingerprint(),
            "f49df2534ef3a4397bb5c142bc5f6974ab8e4627945e912956c02294c0a106eb"
        );
    }

    #[test]
    fn read_and_write_types_produce_the_same_fingerprint() {
        let read = example_playlist();
        let write = PlaylistWrite {
            id: read.id,
            fingerprint: "ignored".to_string(),
            last_sync_fingerprint: Some("ignored".to_string()),
            name: read.name.clone(),
            slug: read.slug.clone(),
            description: read.description.clone(),
            public: read.public,
            planned_broadcast: read.planned_broadcast.clone(),
            items: read.items.clone(),
            queue: read.queue.clone(),
        };

        assert_eq!(read.fingerprint(), write.fingerprint());
    }

    #[test]
    fn local_only_fields_do_not_affect_the_fingerprint() {
        let mut changed = example_playlist();
        changed.id = Uuid::parse_str(CHANGED_PLAYLIST_ID).unwrap();
        changed.created_at = timestamp(0);
        changed.last_modified_at = timestamp(0);
        changed.fingerprint = "different".to_string();

        assert_eq!(example_playlist().fingerprint(), changed.fingerprint());
    }

    #[test]
    fn item_ids_affect_the_fingerprint() {
        let original = example_playlist();
        let mut changed = example_playlist();
        let new_id = Uuid::parse_str(CHANGED_ITEM_ID).unwrap();
        match &mut changed.items[0] {
            PlaylistItem::Song(song) => song.base.id = new_id,
            _ => unreachable!("the fixture's first item is a song"),
        }

        assert_ne!(original.fingerprint(), changed.fingerprint());
    }

    #[test]
    fn queue_item_ids_affect_the_fingerprint() {
        let mut original = example_playlist();
        original.queue = vec![PlaylistItem::AirBreak(AirBreak {
            base: base(QUEUE_AIR_BREAK_ITEM_ID, 90_000, ""),
        })];

        let mut changed = original.clone();
        let new_id = Uuid::parse_str(CHANGED_ITEM_ID).unwrap();
        match &mut changed.queue[0] {
            PlaylistItem::AirBreak(air_break) => air_break.base.id = new_id,
            _ => unreachable!("the queue fixture contains an air break"),
        }

        assert_ne!(original.fingerprint(), changed.fingerprint());
    }

    #[test]
    fn object_key_order_does_not_affect_the_fingerprint() {
        let mut a = example_playlist();
        let mut b = example_playlist();

        if let PlaylistItem::Song(song) = &mut a.items[0] {
            song.content = song_metadata(&[("artist", "a"), ("title", "b")]);
        }
        if let PlaylistItem::Song(song) = &mut b.items[0] {
            song.content = song_metadata(&[("title", "b"), ("artist", "a")]);
        }

        assert_eq!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn relations_do_not_affect_the_playlist_fingerprint() {
        let original = example_playlist();

        let mut changed = example_playlist();
        changed.show_ids = vec![
            Uuid::parse_str(SET_SHOW_ID_1).unwrap(),
            Uuid::parse_str(SET_SHOW_ID_2).unwrap(),
        ];
        changed.dj_ids.clear();
        changed.show_ids_fingerprint = "ignored".to_string();
        changed.dj_ids_fingerprint = "ignored".to_string();

        assert_eq!(original.fingerprint(), changed.fingerprint());
    }

    #[test]
    fn relation_fingerprint_is_order_independent() {
        let ids = vec![
            Uuid::parse_str(SET_SHOW_ID_1).unwrap(),
            Uuid::parse_str(SET_SHOW_ID_2).unwrap(),
        ];
        let mut reversed = ids.clone();
        reversed.reverse();

        assert_eq!(relation_fingerprint(&ids), relation_fingerprint(&reversed));
    }

    #[test]
    fn relation_fingerprint_matches_the_expected_hashes() {
        assert_eq!(
            relation_fingerprint(&[]),
            "4f53cda18c2baa0c0354bb5f9a3ecbe5ed12ab4d8e11ba873c2f11161202b945"
        );
        assert_eq!(
            relation_fingerprint(&[
                Uuid::parse_str("c11e083e-773d-43fe-be2a-162310928c01").unwrap()
            ]),
            "9a5c1fa62b327daef205fa86424970006d3fdd934a0c39a45458d9ab56f9ff70"
        );
    }

    #[test]
    fn relation_fingerprint_changes_with_membership() {
        let empty = relation_fingerprint(&[]);
        let one = relation_fingerprint(&[Uuid::parse_str(SET_SHOW_ID_1).unwrap()]);
        let two = relation_fingerprint(&[
            Uuid::parse_str(SET_SHOW_ID_1).unwrap(),
            Uuid::parse_str(SET_SHOW_ID_2).unwrap(),
        ]);

        assert_ne!(empty, one);
        assert_ne!(one, two);
    }

    #[test]
    fn planned_broadcast_presence_affects_the_fingerprint() {
        let original = example_playlist();
        let mut without_broadcast = original.clone();
        without_broadcast.planned_broadcast = None;

        assert_ne!(original.fingerprint(), without_broadcast.fingerprint());
    }

    #[test]
    fn planned_broadcast_fields_affect_the_fingerprint() {
        let original = example_playlist();

        let mut changed_start = original.clone();
        changed_start.planned_broadcast.as_mut().unwrap().start = timestamp(1_234_567_891);
        assert_ne!(original.fingerprint(), changed_start.fingerprint());

        let mut changed_station = original.clone();
        changed_station
            .planned_broadcast
            .as_mut()
            .unwrap()
            .station_id = Some(Uuid::parse_str(SET_BROADCAST_STATION_ID).unwrap());
        assert_ne!(original.fingerprint(), changed_station.fingerprint());

        let mut changed_duration = original.clone();
        changed_duration
            .planned_broadcast
            .as_mut()
            .unwrap()
            .duration_ms += 1;
        assert_ne!(original.fingerprint(), changed_duration.fingerprint());
    }

    #[test]
    fn content_changes_affect_the_fingerprint() {
        let original = example_playlist();

        let mut renamed = example_playlist();
        renamed.name = "Different Name".to_string();
        assert_ne!(original.fingerprint(), renamed.fingerprint());

        let mut unpublished = example_playlist();
        unpublished.public = false;
        assert_ne!(original.fingerprint(), unpublished.fingerprint());

        let mut reordered = example_playlist();
        reordered.items.reverse();
        assert_ne!(original.fingerprint(), reordered.fingerprint());

        let mut different_offset = example_playlist();
        if let PlaylistItem::Song(song) = &mut different_offset.items[0] {
            song.base.start_offset_ms = Some(1_500);
        }
        assert_ne!(original.fingerprint(), different_offset.fingerprint());

        let mut different_queue = example_playlist();
        different_queue.queue = vec![PlaylistItem::AirBreak(AirBreak {
            base: base(QUEUE_AIR_BREAK_ITEM_ID, 90_000, ""),
        })];
        assert_ne!(original.fingerprint(), different_queue.fingerprint());
    }

    #[test]
    fn no_slug_is_hashed_as_the_empty_string() {
        let mut playlist = example_playlist();
        playlist.slug = None;

        let mut empty_slug = example_playlist();
        empty_slug.slug = Some(String::new());

        assert_eq!(playlist.fingerprint(), empty_slug.fingerprint());
    }

    #[test]
    fn fingerprint_is_lowercase_hex_sha256() {
        let fingerprint = example_playlist().fingerprint();
        assert_eq!(fingerprint.len(), 64);
        assert!(
            fingerprint
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }
}
