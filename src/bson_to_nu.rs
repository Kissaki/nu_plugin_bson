use bson::{Bson, Document};
use nu_protocol::{LabeledError, Record, Span, Value};

// TODO: Explore RawDocument and RawDocumentBuf and raw bson crate

pub(crate) fn bson_parse_error(error: bson::error::Error, span: Span) -> LabeledError {
    LabeledError::new("Failed to parse BSON").with_label(error.to_string(), span)
}

pub fn convert_document(doc: &Document, span: Span) -> Result<Value, LabeledError> {
    let entries = doc
        .iter()
        .map(|(key, value)| -> Result<(String, Value), LabeledError> {
            let value = convert_value(value, span).map_err(|error| with_key(error, key))?;
            Ok((key.clone(), value))
        })
        .collect::<Result<Vec<_>, LabeledError>>()?;

    Ok(Value::record(Record::from_iter(entries), span))
}

/// Prefix the error labels with the key. Nested keys add up to a path.
fn with_key(mut error: LabeledError, key: &str) -> LabeledError {
    for label in error.labels.iter_mut() {
        label.text = format!("{key}: {}", label.text);
    }
    error
}

pub fn convert_value(val: &Bson, span: Span) -> Result<Value, LabeledError> {
    match val {
        Bson::Document(doc) => convert_document(doc, span),
        Bson::Array(inner_arr) => convert_array(inner_arr, span),
        Bson::String(s) => Ok(Value::string(s.clone(), span)),
        Bson::Int32(i) => Ok(Value::int(*i as i64, span)),
        Bson::Int64(i) => Ok(Value::int(*i, span)),
        Bson::Double(d) => Ok(Value::float(*d, span)),
        Bson::Boolean(b) => Ok(Value::bool(*b, span)),
        Bson::Null => Ok(Value::nothing(span)),
        Bson::Binary(b) => Ok(Value::binary(b.bytes.clone(), span)),
        Bson::DateTime(dt) => bson_datetime_to_value(*dt, span),
        _ => Err(LabeledError::new("Unsupported BSON type").with_label(
            format!(
                "Cannot convert BSON type {:?} to a Nushell value",
                val.element_type()
            ),
            span,
        )),
    }
}

fn bson_datetime_to_value(dt: bson::DateTime, span: Span) -> Result<Value, LabeledError> {
    let millis = dt.timestamp_millis();

    let Some(datetime) =
        nu_protocol::DateTime::from_unix_millis(millis, nu_protocol::jiff::tz::Offset::UTC)
    else {
        return Err(LabeledError::new("BSON datetime out of range").with_label(
            format!("BSON datetime {millis} ms cannot be represented as a Nushell date"),
            span,
        ));
    };

    Ok(Value::date(datetime, span))
}

pub fn convert_array(arr: &[Bson], span: Span) -> Result<Value, LabeledError> {
    let values = arr
        .iter()
        .map(|value| convert_value(value, span))
        .collect::<Result<Vec<_>, LabeledError>>()?;

    Ok(Value::list(values, span))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_common::{rec, span};
    use bson::Binary;
    use bson::spec::BinarySubtype::Generic;

    fn doc(fields: Vec<(&str, Bson)>) -> Document {
        let mut doc = Document::new();
        for (key, value) in fields {
            doc.insert(key, value);
        }
        doc
    }

    fn converted(val: &Bson, span: Span) -> Value {
        convert_value(val, span).expect("conversion should succeed")
    }

    #[test]
    fn bson_int32_to_nu() {
        let span = span();
        assert_eq!(converted(&Bson::Int32(7), span), Value::int(7, span));
    }

    #[test]
    fn bson_int64_to_nu() {
        let span = span();
        assert_eq!(converted(&Bson::Int64(9), span), Value::int(9, span));
    }

    #[test]
    fn bson_double_to_nu() {
        let span = span();
        assert_eq!(
            converted(&Bson::Double(1.25), span),
            Value::float(1.25, span)
        );
    }

    #[test]
    fn bson_string_to_nu() {
        let span = span();
        assert_eq!(
            converted(&Bson::String("s".to_owned()), span),
            Value::string("s", span)
        );
    }

    #[test]
    fn bson_bool_to_nu() {
        let span = span();
        assert_eq!(
            converted(&Bson::Boolean(false), span),
            Value::bool(false, span)
        );
    }

    #[test]
    fn bson_null_to_nu() {
        let span = span();
        assert_eq!(converted(&Bson::Null, span), Value::nothing(span));
    }

    #[test]
    fn bson_binary_to_nu() {
        let span = span();
        assert_eq!(
            converted(
                &Binary {
                    subtype: Generic,
                    bytes: vec![1, 2, 3, 4],
                }
                .into(),
                span
            ),
            Value::binary(vec![1, 2, 3, 4], span)
        );
    }

    fn expected_date(millis: i64, span: Span) -> Value {
        Value::date(
            nu_protocol::DateTime::UNIX_EPOCH
                .checked_add_nanos(millis * 1_000_000)
                .expect("valid timestamp"),
            span,
        )
    }

    #[test]
    fn bson_datetime_to_nu() {
        let span = span();
        // 2024-01-02T03:04:05.678Z
        let millis = 1_704_164_645_678;

        assert_eq!(
            converted(&Bson::DateTime(bson::DateTime::from_millis(millis)), span),
            expected_date(millis, span)
        );
    }

    #[test]
    fn bson_datetime_before_epoch_to_nu() {
        let span = span();
        let millis = -1;

        assert_eq!(
            converted(&Bson::DateTime(bson::DateTime::from_millis(millis)), span),
            expected_date(millis, span)
        );
    }

    #[test]
    fn unsupported_bson_type_returns_error() {
        assert!(convert_value(&Bson::Symbol("x".to_owned()), span()).is_err());
    }

    #[test]
    fn out_of_range_bson_datetime_returns_error() {
        assert!(convert_value(&Bson::DateTime(bson::DateTime::MIN), span()).is_err());
    }

    #[test]
    fn conversion_error_includes_key_path() {
        let nested = doc(vec![("id", Bson::Symbol("x".to_owned()))]);
        let bson = Bson::Document(doc(vec![(
            "users",
            Bson::Array(vec![Bson::Document(nested)]),
        )]));

        let error = convert_value(&bson, span()).unwrap_err();
        assert_eq!(
            error.labels[0].text,
            "users: id: Cannot convert BSON type Symbol to a Nushell value"
        );
    }

    #[test]
    fn bson_document_to_nu_record() {
        let span = span();
        let nested = doc(vec![
            ("name", Bson::String("Alice".to_owned())),
            ("age", Bson::Int64(30)),
        ]);
        let bson = Bson::Document(doc(vec![("user", Bson::Document(nested))]));

        let expected_nested = rec(
            vec!["name", "age"],
            vec![Value::string("Alice", span), Value::int(30, span)],
            span,
        );
        let expected = rec(vec!["user"], vec![expected_nested], span);

        assert_eq!(converted(&bson, span), expected);
    }

    #[test]
    fn bson_document_to_nu_preserves_field_order() {
        let span = span();
        let bson = Bson::Document(doc(vec![
            ("z", Bson::Int64(1)),
            ("a", Bson::Int64(2)),
            ("m", Bson::Int64(3)),
        ]));

        let value = converted(&bson, span);
        let Value::Record { val, .. } = value else {
            panic!("expected a record");
        };

        let keys: Vec<String> = val.iter().map(|(key, _)| key.clone()).collect();
        assert_eq!(keys, vec!["z", "a", "m"]);
    }

    #[test]
    fn bson_document_to_nu_object_record_semantics() {
        // In Nushell/JSON terms this is an object; in Nushell it's a record.
        let span = span();
        let bson = Bson::Document(doc(vec![
            ("k", Bson::String("v".to_owned())),
            ("n", Bson::Int64(1)),
            ("flag", Bson::Boolean(false)),
        ]));

        let expected = rec(
            vec!["k", "n", "flag"],
            vec![
                Value::string("v", span),
                Value::int(1, span),
                Value::bool(false, span),
            ],
            span,
        );

        assert_eq!(converted(&bson, span), expected);
    }

    #[test]
    fn bson_array_to_nu_list() {
        let span = span();
        let bson = Bson::Array(vec![
            Bson::Int64(1),
            Bson::String("two".to_owned()),
            Bson::Boolean(true),
            Bson::Null,
        ]);

        let expected = Value::list(
            vec![
                Value::int(1, span),
                Value::string("two", span),
                Value::bool(true, span),
                Value::nothing(span),
            ],
            span,
        );

        assert_eq!(converted(&bson, span), expected);
    }

    #[test]
    fn bson_array_of_documents_to_nu_table() {
        let span = span();
        let bson = Bson::Array(vec![
            Bson::Document(doc(vec![
                ("name", Bson::String("a".to_owned())),
                ("score", Bson::Int64(10)),
            ])),
            Bson::Document(doc(vec![
                ("name", Bson::String("b".to_owned())),
                ("score", Bson::Int64(20)),
            ])),
        ]);

        let row1 = rec(
            vec!["name", "score"],
            vec![Value::string("a", span), Value::int(10, span)],
            span,
        );
        let row2 = rec(
            vec!["name", "score"],
            vec![Value::string("b", span), Value::int(20, span)],
            span,
        );
        let expected = Value::list(vec![row1, row2], span);

        assert_eq!(converted(&bson, span), expected);
    }
}
