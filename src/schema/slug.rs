/// Slug validation
///
/// Rules:
/// - `None` is valid (slug is optional)
/// - `Some("")` or whitespace-only is invalid
/// - length 1..=64 characters
/// - only lowercase alphanumeric (`a-z`, `0-9`) and hyphens (`-`)
/// - must not start or end with `-`
/// - must not contain `--` (consecutive hyphens)

pub const SLUG_PATTERN: &str = r"^[a-z0-9]+(?:-[a-z0-9]+)*$";
pub const SLUG_MAX_LENGTH: usize = 64;
pub const SLUG_MIN_LENGTH: usize = 1;

/// Check if a slug string satisfies the format without allocating an error message.
pub fn is_valid_slug(slug: &str) -> bool {
    validate_slug(slug).is_ok()
}

/// Validate a single slug string. Returns `Ok(())` if valid, otherwise an error message.
pub fn validate_slug(slug: &str) -> Result<(), String> {
    if slug.is_empty() {
        return Err("slug must not be empty".to_string());
    }

    if slug.len() < SLUG_MIN_LENGTH || slug.len() > SLUG_MAX_LENGTH {
        return Err(format!(
            "slug must be between {} and {} characters",
            SLUG_MIN_LENGTH, SLUG_MAX_LENGTH
        ));
    }

    if slug.trim() != slug {
        return Err("slug must not have leading or trailing whitespace".to_string());
    }

    if slug.starts_with('-') || slug.ends_with('-') {
        return Err("slug must not start or end with '-'".to_string());
    }

    if slug.contains("--") {
        return Err("slug must not contain consecutive '-'".to_string());
    }

    for c in slug.chars() {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(
                "slug must contain only lowercase alphanumeric characters and '-'".to_string(),
            );
        }
    }

    Ok(())
}

/// Validate an optional slug (`None` is valid).
pub fn validate_slug_opt(slug: &Option<String>) -> Result<(), String> {
    match slug {
        Some(s) => validate_slug(s),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_slugs() {
        let valid = [
            "a",
            "abc",
            "a1",
            "my-playlist",
            "my-playlist-123",
            "abc-def-ghi",
            "0-1-2",
            &"a".repeat(64),
        ];
        for s in valid {
            assert!(is_valid_slug(s), "expected valid: {s}");
            assert!(validate_slug(s).is_ok(), "expected valid: {s}");
        }
    }

    #[test]
    fn invalid_slugs() {
        let cases = [
            ("", "empty"),
            (" ", "whitespace"),
            ("  ", "whitespace"),
            (" my-slug", "leading space"),
            ("my-slug ", "trailing space"),
            ("My-Slug", "uppercase"),
            ("my_slug", "underscore"),
            ("my slug", "space inside"),
            ("-my-slug", "leading hyphen"),
            ("my-slug-", "trailing hyphen"),
            ("my--slug", "consecutive hyphens"),
            ("my--slug--test", "consecutive hyphens"),
            ("slug!", "special char"),
            ("slug.", "dot"),
            (&"a".repeat(65), "too long"),
            ("Äbc", "non-ascii"),
        ];
        for (s, reason) in cases {
            assert!(!is_valid_slug(s), "expected invalid ({reason}): {s:?}");
            assert!(
                validate_slug(s).is_err(),
                "expected invalid ({reason}): {s:?}"
            );
        }
    }

    #[test]
    fn optional_validation() {
        assert!(validate_slug_opt(&None).is_ok());
        assert!(validate_slug_opt(&Some("valid-slug".to_string())).is_ok());
        assert!(validate_slug_opt(&Some("Invalid".to_string())).is_err());
        assert!(validate_slug_opt(&Some("".to_string())).is_err());
    }

    #[test]
    fn length_boundaries() {
        assert!(validate_slug("a").is_ok());
        assert!(validate_slug(&"a".repeat(64)).is_ok());
        assert!(validate_slug(&"a".repeat(65)).is_err());
    }
}
