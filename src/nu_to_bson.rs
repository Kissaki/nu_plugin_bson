use bson::spec::BinarySubtype::Generic;
use bson::{Binary, Bson, Document};
use nu_protocol::{Span, Value};

pub fn nu_value_to_nu_bson_binary(val: &Value) -> Value {
    let bson = nu_value_to_bson(val);
    let doc = bson.as_document().unwrap();
    document_to_nubinary(doc, val.span())
}

pub fn nu_value_to_bson(val: &Value) -> Bson {
    match val {
        Value::Bool { val, .. } => Bson::Boolean(*val),
        Value::Int { val, .. } => Bson::Int64(*val),
        Value::Float { val, .. } => Bson::Double(*val),
        Value::String { val, .. } => Bson::String(val.to_string()),
        Value::Glob { val, .. } => Bson::String(val.to_string()),
        Value::Filesize { val, .. } => Bson::Int64(i64::from(*val)),
        Value::Duration { val, .. } => Bson::Int64(*val),
        Value::Date { val, .. } => Bson::DateTime(bson::DateTime::from_millis(
            val.timestamp().as_millisecond(),
        )),
        Value::Range { val, .. } => Bson::String(val.to_string()),
        Value::Record { val, .. } => {
            let mut doc = Document::new();
            for x in val.iter() {
                let key = x.0;
                let bson_value = nu_value_to_bson(x.1);
                doc.insert(key, bson_value);
            }
            doc.into()
        }
        Value::List { vals, .. } => {
            let a = vals.iter().map(nu_value_to_bson).collect();
            Bson::Array(a)
        }
        // Closure is missing transformation mapping
        Value::Closure { .. } => Bson::Null,
        Value::Error { error, .. } => Bson::String(error.to_string()),
        Value::Binary { val, .. } => Binary {
            subtype: Generic,
            bytes: val.to_vec(),
        }
        .into(),
        Value::CellPath { val, .. } => Bson::String(val.to_string()),
        // Custom is missing transformation mapping
        Value::Custom { .. } => Bson::Null,
        Value::Nothing { .. } => Bson::Null,
    }
}

pub fn document_to_nubinary(doc: &Document, span: Span) -> Value {
    let b: Vec<u8> = doc.to_vec().unwrap();
    Value::binary(b, span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_common::{rec, span};
    use std::io::Cursor;

    #[test]
    fn bool_to_bson() {
        assert_eq!(
            nu_value_to_bson(&Value::bool(true, span())),
            Bson::Boolean(true)
        );
    }

    #[test]
    fn int_to_bson() {
        assert_eq!(nu_value_to_bson(&Value::int(42, span())), Bson::Int64(42));
    }

    #[test]
    fn float_to_bson() {
        assert_eq!(
            nu_value_to_bson(&Value::float(3.5, span())),
            Bson::Double(3.5)
        );
    }

    #[test]
    fn string_to_bson() {
        assert_eq!(
            nu_value_to_bson(&Value::string("hello", span())),
            Bson::String("hello".to_owned())
        );
    }

    #[test]
    fn nothing_to_bson() {
        assert_eq!(nu_value_to_bson(&Value::nothing(span())), Bson::Null);
    }

    #[test]
    fn binary_to_bson() {
        assert_eq!(
            nu_value_to_bson(&Value::binary(vec![1, 2, 3, 4], span())),
            Binary {
                subtype: Generic,
                bytes: vec![1, 2, 3, 4],
            }
            .into()
        );
    }

    #[test]
    fn date_to_bson_preserves_utc_instant() {
        let span = span();
        // 2024-01-02T03:04:05.678Z
        let dt = nu_protocol::DateTime::UNIX_EPOCH
            .checked_add_nanos(1_704_164_645_678_i64 * 1_000_000)
            .expect("valid timestamp");

        assert_eq!(
            nu_value_to_bson(&Value::date(dt, span)),
            Bson::DateTime(bson::DateTime::from_millis(1_704_164_645_678))
        );
    }

    #[test]
    fn record_to_bson() {
        let span = span();
        let nested = rec(
            vec!["name", "age"],
            vec![Value::string("Alice", span), Value::int(30, span)],
            span,
        );
        let record = rec(vec!["user"], vec![nested], span);

        let mut expected_nested = Document::new();
        expected_nested.insert("name", Bson::String("Alice".to_owned()));
        expected_nested.insert("age", Bson::Int64(30));
        let mut expected = Document::new();
        expected.insert("user", Bson::Document(expected_nested));

        assert_eq!(nu_value_to_bson(&record), Bson::Document(expected));
    }

    #[test]
    fn object_to_bson_has_record_semantics() {
        // In Nushell/JSON terms this is an object; in Nushell it's a record.
        let span = span();
        let object = rec(
            vec!["k", "n", "flag"],
            vec![
                Value::string("v", span),
                Value::int(1, span),
                Value::bool(false, span),
            ],
            span,
        );

        let mut expected = Document::new();
        expected.insert("k", Bson::String("v".to_owned()));
        expected.insert("n", Bson::Int64(1));
        expected.insert("flag", Bson::Boolean(false));

        assert_eq!(nu_value_to_bson(&object), Bson::Document(expected));
    }

    #[test]
    fn list_to_bson_array() {
        let span = span();
        let list = Value::list(
            vec![
                Value::int(1, span),
                Value::string("two", span),
                Value::bool(true, span),
                Value::nothing(span),
            ],
            span,
        );

        assert_eq!(
            nu_value_to_bson(&list),
            Bson::Array(vec![
                Bson::Int64(1),
                Bson::String("two".to_owned()),
                Bson::Boolean(true),
                Bson::Null,
            ])
        );
    }

    #[test]
    fn table_to_bson_array_of_documents() {
        let span = span();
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
        let table = Value::list(vec![row1, row2], span);

        let mut doc1 = Document::new();
        doc1.insert("name", Bson::String("a".to_owned()));
        doc1.insert("score", Bson::Int64(10));
        let mut doc2 = Document::new();
        doc2.insert("name", Bson::String("b".to_owned()));
        doc2.insert("score", Bson::Int64(20));

        assert_eq!(
            nu_value_to_bson(&table),
            Bson::Array(vec![Bson::Document(doc1), Bson::Document(doc2)])
        );
    }

    #[test]
    fn document_to_nubinary_encodes_document() {
        let mut doc = Document::new();
        doc.insert("x", Bson::Int32(1));

        let encoded = document_to_nubinary(&doc, span());
        let bytes = encoded.as_binary().expect("binary").to_vec();
        assert_eq!(Document::from_reader(Cursor::new(bytes)).unwrap(), doc);
    }
}
