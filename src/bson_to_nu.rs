use bson::{Bson, Document};
use nu_protocol::{Record, Span, Value};
use std::io::{Cursor, Read};

// TODO: Explore RawDocument and RawDocumentBut and raw bson crate

// Possibly multiple
pub fn parse_binary(val: &Vec<u8>) -> Vec<Document> {
    let mut docs: Vec<Document> = Vec::new();

    // let raw = RawDocumentBuf::from_bytes(val).unwrap();
    // println!("{:?}", raw);
    // let doc = Document::try_from(raw).unwrap();
    // docs.push(doc);
    // docs

    let mut cursor = Cursor::new(val);

    // TODO: Should handle/forward Err
    while let Ok(doc) = Document::from_reader(cursor.by_ref()) {
        docs.push(doc);
    }

    docs
}

pub fn convert_binary(val: &Vec<u8>) -> Vec<Value> {
    let span = Span::unknown();

    let mapped: Vec<Value> = parse_binary(val)
        .iter()
        .map(|doc| convert_document(doc, span))
        .collect();

    Vec::from_iter(mapped)
}

pub fn convert_document(doc: &Document, span: Span) -> Value {
    let entries = doc
        .iter()
        .map(|(key, value)| (key.clone(), convert_value(value, span)))
        .collect::<Vec<_>>();

    let r = Record::from_iter(entries);
    Value::record(r, span)
}

pub fn convert_value(val: &Bson, span: Span) -> Value {
    match val {
        Bson::Document(doc) => convert_document(doc, span),
        Bson::Array(inner_arr) => convert_array(inner_arr, span),
        Bson::String(s) => Value::string(s.clone(), span),
        Bson::Int32(i) => Value::int(*i as i64, span),
        Bson::Int64(i) => Value::int(*i, span),
        Bson::Double(d) => Value::float(*d, span),
        Bson::Boolean(b) => Value::bool(*b, span),
        Bson::Null => Value::nothing(span),
        Bson::Binary(b) => {
            let bin = b.bytes.clone();
            Value::binary(bin, Span::unknown())
        }
        Bson::DateTime(dt) => bson_datetime_to_value(*dt, span),
        // _ => Value::nothing(Span::unknown()),
        _ => panic!("Unhandled BSON type {}", val),
    }
}

fn bson_datetime_to_value(dt: bson::DateTime, span: Span) -> Value {
    let millis = dt.timestamp_millis();

    match nu_protocol::DateTime::from_unix_millis(millis, nu_protocol::jiff::tz::Offset::UTC) {
        Some(datetime) => Value::date(datetime, span),
        None => Value::error(
            nu_protocol::ShellError::Generic(nu_protocol::shell_error::generic::GenericError::new(
                "BSON datetime out of range",
                format!("BSON datetime {millis} ms cannot be represented as a Nushell date"),
                span,
            )),
            span,
        ),
    }
}

pub fn convert_array(arr: &[Bson], span: Span) -> Value {
    Value::list(
        arr.iter().map(|value| convert_value(value, span)).collect(),
        span,
    )
}

pub fn convert_document2(doc: &Document) -> Value {
    let entries = doc
        .iter()
        .map(|(key, value)| (key.clone(), convert_value(value, Span::unknown())))
        .collect::<Vec<_>>();

    let r = Record::from_iter(entries);
    Value::record(r, Span::unknown())
}

pub fn convert_value2(val: &Bson) -> Value {
    match val {
        Bson::Document(doc) => convert_document(doc, Span::unknown()),
        Bson::Array(inner_arr) => convert_array(inner_arr, Span::unknown()),
        Bson::String(s) => Value::string(s.clone(), Span::unknown()),
        Bson::Int32(i) => Value::int(*i as i64, Span::unknown()),
        Bson::Int64(i) => Value::int(*i, Span::unknown()),
        Bson::Double(d) => Value::float(*d, Span::unknown()),
        Bson::Boolean(b) => Value::bool(*b, Span::unknown()),
        Bson::Null => Value::nothing(Span::unknown()),
        Bson::Binary(b) => {
            let bin = b.bytes.clone();
            Value::binary(bin, Span::unknown())
        }
        Bson::DateTime(dt) => bson_datetime_to_value(*dt, Span::unknown()),
        // _ => Value::nothing(Span::unknown()),
        _ => panic!("Unhandled BSON type {}", val),
    }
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

    #[test]
    fn bson_int32_to_nu() {
        let span = span();
        assert_eq!(convert_value(&Bson::Int32(7), span), Value::int(7, span));
    }

    #[test]
    fn bson_int64_to_nu() {
        let span = span();
        assert_eq!(convert_value(&Bson::Int64(9), span), Value::int(9, span));
    }

    #[test]
    fn bson_double_to_nu() {
        let span = span();
        assert_eq!(
            convert_value(&Bson::Double(1.25), span),
            Value::float(1.25, span)
        );
    }

    #[test]
    fn bson_string_to_nu() {
        let span = span();
        assert_eq!(
            convert_value(&Bson::String("s".to_owned()), span),
            Value::string("s", span)
        );
    }

    #[test]
    fn bson_bool_to_nu() {
        let span = span();
        assert_eq!(
            convert_value(&Bson::Boolean(false), span),
            Value::bool(false, span)
        );
    }

    #[test]
    fn bson_null_to_nu() {
        let span = span();
        assert_eq!(convert_value(&Bson::Null, span), Value::nothing(span));
    }

    #[test]
    fn bson_binary_to_nu() {
        let span = span();
        assert_eq!(
            convert_value(
                &Binary {
                    subtype: Generic,
                    bytes: vec![1, 2, 3, 4],
                }
                .into(),
                span
            ),
            Value::binary(vec![1, 2, 3, 4], Span::unknown())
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
            convert_value(&Bson::DateTime(bson::DateTime::from_millis(millis)), span),
            expected_date(millis, span)
        );
    }

    #[test]
    fn bson_datetime_before_epoch_to_nu() {
        let span = span();
        let millis = -1;

        assert_eq!(
            convert_value(&Bson::DateTime(bson::DateTime::from_millis(millis)), span),
            expected_date(millis, span)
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

        assert_eq!(convert_value(&bson, span), expected);
    }

    #[test]
    fn bson_document_to_nu_preserves_field_order() {
        let span = span();
        let bson = Bson::Document(doc(vec![
            ("z", Bson::Int64(1)),
            ("a", Bson::Int64(2)),
            ("m", Bson::Int64(3)),
        ]));

        let value = convert_value(&bson, span);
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

        assert_eq!(convert_value(&bson, span), expected);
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

        assert_eq!(convert_value(&bson, span), expected);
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

        assert_eq!(convert_value(&bson, span), expected);
    }
}
