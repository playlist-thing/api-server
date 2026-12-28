//! Limits for playlist request payloads.
//!
//! [`MAX_REQUEST_BODY_SIZE`] bounds the raw HTTP request body (enforced by the
//! `BodySizeLimit` middleware), while the remaining limits bound the
//! collections and strings that would otherwise be expensive to parse,
//! validate, or store.

use std::collections::HashMap;

use uuid::Uuid;

use crate::schema::playlist::{BasePlaylistItem, PlaylistItem, PlaylistWrite, SongMetadata};

/// Maximum size of a request body, in bytes.
pub const MAX_REQUEST_BODY_SIZE: usize = 1024 * 1024;

pub const MAX_PLAYLIST_ITEMS: usize = 1_000;
pub const MAX_PLAYLIST_QUEUE_ITEMS: usize = 1_000;
pub const MAX_PLAYLIST_SHOW_IDS: usize = 100;
pub const MAX_PLAYLIST_DJ_IDS: usize = 100;

// Length limits below are in bytes and are checked with `str::len()` (O(1)).
pub const MAX_PLAYLIST_NAME_LENGTH: usize = 200;
pub const MAX_PLAYLIST_DESCRIPTION_LENGTH: usize = 10_000;

pub const MAX_PLAYLIST_ITEM_NOTES_LENGTH: usize = 2_000;
pub const MAX_SONG_METADATA_FIELD_LENGTH: usize = 512;
pub const MAX_SONG_ATTRIBUTES: usize = 50;
pub const MAX_SONG_ATTRIBUTE_KEY_LENGTH: usize = 100;
pub const MAX_SONG_ATTRIBUTE_VALUE_LENGTH: usize = 1_000;

/// Validate that a playlist payload is within the configured limits.
pub fn validate_playlist_limits(playlist: &PlaylistWrite) -> Result<(), String> {
    check_length("name", &playlist.name, MAX_PLAYLIST_NAME_LENGTH)?;
    check_length(
        "description",
        &playlist.description,
        MAX_PLAYLIST_DESCRIPTION_LENGTH,
    )?;

    check_items("items", &playlist.items, MAX_PLAYLIST_ITEMS)?;
    check_items("queue", &playlist.queue, MAX_PLAYLIST_QUEUE_ITEMS)?;

    Ok(())
}

/// Validate that a playlist show relation payload is within the configured limits.
pub fn validate_playlist_shows_limits(show_ids: &[Uuid]) -> Result<(), String> {
    check_count("showIds", show_ids.len(), MAX_PLAYLIST_SHOW_IDS)
}

/// Validate that a playlist DJ relation payload is within the configured limits.
pub fn validate_playlist_djs_limits(dj_ids: &[Uuid]) -> Result<(), String> {
    check_count("djIds", dj_ids.len(), MAX_PLAYLIST_DJ_IDS)
}

fn check_count(field: &str, actual: usize, max: usize) -> Result<(), String> {
    if actual > max {
        Err(format!("{field} must contain at most {max} entries"))
    } else {
        Ok(())
    }
}

fn check_length(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.len() > max {
        Err(format!("{field} must be at most {max} bytes"))
    } else {
        Ok(())
    }
}

fn check_items(field: &str, items: &[PlaylistItem], max: usize) -> Result<(), String> {
    check_count(field, items.len(), max)?;

    for (index, item) in items.iter().enumerate() {
        validate_item(item).map_err(|message| format!("{field}[{index}].{message}"))?;
    }

    Ok(())
}

fn validate_item(item: &PlaylistItem) -> Result<(), String> {
    match item {
        PlaylistItem::Song(song) => {
            validate_base_item(&song.base)?;
            validate_song_metadata(&song.content)
        }
        PlaylistItem::AirBreak(air_break) => validate_base_item(&air_break.base),
        PlaylistItem::AirBreakWithBackgroundMusic(air_break) => {
            validate_base_item(&air_break.base)?;
            validate_song_metadata(&air_break.content)
        }
    }
}

fn validate_base_item(base: &BasePlaylistItem) -> Result<(), String> {
    check_length(
        "internalNotes",
        &base.internal_notes,
        MAX_PLAYLIST_ITEM_NOTES_LENGTH,
    )?;
    check_length(
        "publicNotes",
        &base.public_notes,
        MAX_PLAYLIST_ITEM_NOTES_LENGTH,
    )
}

fn validate_song_metadata(metadata: &SongMetadata) -> Result<(), String> {
    let fields = [
        ("artist", &metadata.artist),
        ("title", &metadata.title),
        ("album", &metadata.album),
        ("released", &metadata.released),
        ("label", &metadata.label),
    ];

    for (field, value) in fields {
        check_length(field, value, MAX_SONG_METADATA_FIELD_LENGTH)?;
    }

    validate_attributes(&metadata.attributes)
}

fn validate_attributes(attributes: &HashMap<String, String>) -> Result<(), String> {
    check_count("attributes", attributes.len(), MAX_SONG_ATTRIBUTES)?;

    // Sort the keys so the reported error is deterministic.
    let mut keys: Vec<&String> = attributes.keys().collect();
    keys.sort();

    for key in keys {
        check_length("attributes key", key, MAX_SONG_ATTRIBUTE_KEY_LENGTH)?;
        check_length(
            "attributes value",
            &attributes[key],
            MAX_SONG_ATTRIBUTE_VALUE_LENGTH,
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::schema::playlist::AirBreak;

    const PLAYLIST_ID: &str = "01a9174d-fcca-433b-8850-ec6ce27c4639";
    const ITEM_ID: &str = "a48b2664-9e55-420c-b606-91a5ee3cedec";
    const LONG_NOTES_ITEM_ID: &str = "56591484-97ff-4df3-ac82-c3a3ef6bf20b";

    fn playlist() -> PlaylistWrite {
        PlaylistWrite {
            id: Uuid::parse_str(PLAYLIST_ID).unwrap(),
            fingerprint: String::new(),
            last_sync_fingerprint: None,
            name: "name".to_string(),
            slug: None,
            description: String::new(),
            public: false,
            planned_broadcast: None,
            items: Vec::new(),
            queue: Vec::new(),
        }
    }

    #[test]
    fn valid_playlist() {
        assert!(validate_playlist_limits(&playlist()).is_ok());
    }

    #[test]
    fn rejects_long_name() {
        let mut playlist = playlist();
        playlist.name = "a".repeat(MAX_PLAYLIST_NAME_LENGTH + 1);

        assert!(validate_playlist_limits(&playlist).is_err());
    }

    #[test]
    fn rejects_too_many_items() {
        let mut playlist = playlist();
        playlist.items = (0..MAX_PLAYLIST_ITEMS + 1)
            .map(|_| {
                PlaylistItem::AirBreak(AirBreak {
                    base: BasePlaylistItem {
                        id: Uuid::parse_str(ITEM_ID).unwrap(),
                        duration_ms: 0,
                        internal_notes: String::new(),
                        public_notes: String::new(),
                        start_offset_ms: None,
                    },
                })
            })
            .collect();

        let error = validate_playlist_limits(&playlist).unwrap_err();
        assert!(error.contains("items must contain at most"));
    }

    #[test]
    fn rejects_long_nested_notes() {
        let mut playlist = playlist();
        playlist.items = vec![PlaylistItem::AirBreak(AirBreak {
            base: BasePlaylistItem {
                id: Uuid::parse_str(LONG_NOTES_ITEM_ID).unwrap(),
                duration_ms: 0,
                internal_notes: "a".repeat(MAX_PLAYLIST_ITEM_NOTES_LENGTH + 1),
                public_notes: String::new(),
                start_offset_ms: None,
            },
        })];

        let error = validate_playlist_limits(&playlist).unwrap_err();
        assert_eq!(error, "items[0].internalNotes must be at most 2000 bytes");
    }

    #[test]
    fn lengths_are_measured_in_bytes() {
        assert!(check_length("name", "ää", 4).is_ok());
        assert!(check_length("name", "äää", 4).is_err());
    }
}
