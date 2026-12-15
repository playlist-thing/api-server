//! UTC timestamps shared by the API schema and the database layer.

use std::borrow::Cow;
use std::fmt;

use jiff::Timestamp as JiffTimestamp;
use jiff_sqlx::Timestamp as SqlxTimestamp;
use poem_openapi::{
    registry::{MetaSchema, MetaSchemaRef},
    types::{ParseError, ParseFromJSON, ParseResult, ToJSON, Type},
};
use serde_json::Value;
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueRef, Postgres};
use sqlx::{Decode, Encode};

/// A point in time, stored as `timestamptz` in Postgres.
///
/// Instants are always UTC and are exchanged as RFC 3339 strings with a `Z`
/// suffix, e.g. `2026-08-30T17:24:27.614Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(JiffTimestamp);

impl Timestamp {
    /// Returns the number of milliseconds since the Unix epoch.
    pub fn as_millisecond(self) -> i64 {
        self.0.as_millisecond()
    }

    /// Returns the timestamp as RFC 3339 with a `Z` suffix.
    ///
    /// The fractional second is rendered with 0, 3, 6 or 9 digits, so whole
    /// seconds and milliseconds keep the precision they had under the previous
    /// implementation (`2026-08-30T17:24:27.120Z`, not `.12Z`).
    pub fn to_rfc3339(self) -> String {
        let nanos = self.0.subsec_nanosecond();

        let precision = if nanos == 0 {
            0
        } else if nanos % 1_000_000 == 0 {
            3
        } else if nanos % 1_000 == 0 {
            6
        } else {
            9
        };

        format!("{:.precision$}", self.0)
    }
}

impl From<JiffTimestamp> for Timestamp {
    fn from(timestamp: JiffTimestamp) -> Self {
        Self(timestamp)
    }
}

impl From<Timestamp> for JiffTimestamp {
    fn from(timestamp: Timestamp) -> Self {
        timestamp.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_rfc3339())
    }
}

impl Type for Timestamp {
    const IS_REQUIRED: bool = true;

    type RawValueType = Self;

    type RawElementValueType = Self;

    fn name() -> Cow<'static, str> {
        "string_date-time".into()
    }

    fn schema_ref() -> MetaSchemaRef {
        MetaSchemaRef::Inline(Box::new(MetaSchema::new_with_format("string", "date-time")))
    }

    fn as_raw_value(&self) -> Option<&Self::RawValueType> {
        Some(self)
    }

    fn raw_element_iter<'a>(
        &'a self,
    ) -> Box<dyn Iterator<Item = &'a Self::RawElementValueType> + 'a> {
        Box::new(self.as_raw_value().into_iter())
    }
}

impl ToJSON for Timestamp {
    fn to_json(&self) -> Option<Value> {
        Some(Value::String(self.to_rfc3339()))
    }
}

impl ParseFromJSON for Timestamp {
    fn parse_from_json(value: Option<Value>) -> ParseResult<Self> {
        let value = value.unwrap_or_default();
        if let Value::String(value) = value {
            Ok(value.parse::<JiffTimestamp>()?.into())
        } else {
            Err(ParseError::expected_type(value))
        }
    }
}

impl sqlx::Type<Postgres> for Timestamp {
    fn type_info() -> PgTypeInfo {
        <SqlxTimestamp as sqlx::Type<Postgres>>::type_info()
    }
}

impl PgHasArrayType for Timestamp {
    fn array_type_info() -> PgTypeInfo {
        <SqlxTimestamp as PgHasArrayType>::array_type_info()
    }
}

impl Encode<'_, Postgres> for Timestamp {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        SqlxTimestamp::from(self.0).encode_by_ref(buf)
    }
}

impl Decode<'_, Postgres> for Timestamp {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        Ok(SqlxTimestamp::decode(value)?.to_jiff().into())
    }
}

#[cfg(test)]
mod tests {
    use poem_openapi::types::ParseFromJSON;

    use super::*;

    #[test]
    fn serializes_with_a_z_suffix() {
        let timestamp = JiffTimestamp::from_second(1_234_567_890).unwrap();
        assert_eq!(
            Timestamp::from(timestamp).to_json(),
            Some(Value::String("2009-02-13T23:31:30Z".to_string()))
        );
    }

    #[test]
    fn serializes_milliseconds_as_three_digits() {
        let timestamp = JiffTimestamp::from_millisecond(1_234_567_890_120).unwrap();
        assert_eq!(
            Timestamp::from(timestamp).to_json(),
            Some(Value::String("2009-02-13T23:31:30.120Z".to_string()))
        );
    }

    #[test]
    fn serializes_microseconds_as_six_digits() {
        let timestamp = JiffTimestamp::from_microsecond(1_234_567_890_120_004).unwrap();
        assert_eq!(
            Timestamp::from(timestamp).to_json(),
            Some(Value::String("2009-02-13T23:31:30.120004Z".to_string()))
        );
    }

    #[test]
    fn display_matches_the_json_form() {
        let timestamp =
            Timestamp::from(JiffTimestamp::from_millisecond(1_234_567_890_120).unwrap());

        let Some(Value::String(json)) = timestamp.to_json() else {
            panic!("timestamps serialize to strings");
        };

        assert_eq!(timestamp.to_string(), json);
    }

    #[test]
    fn parses_rfc3339_into_utc() {
        let timestamp =
            Timestamp::parse_from_json(Some(Value::String("2009-02-13T23:31:30.120Z".to_string())))
                .unwrap();

        assert_eq!(timestamp.as_millisecond(), 1_234_567_890_120);
    }

    #[test]
    fn parses_offsets_into_the_same_instant() {
        let timestamp = Timestamp::parse_from_json(Some(Value::String(
            "2009-02-14T00:31:30.120+01:00".to_string(),
        )))
        .unwrap();

        assert_eq!(timestamp.as_millisecond(), 1_234_567_890_120);
    }

    #[test]
    fn rejects_non_strings() {
        assert!(Timestamp::parse_from_json(Some(Value::from(1_234_567_890))).is_err());
    }
}
