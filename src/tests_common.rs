use nu_protocol::{Record, Span, Value};

pub fn span() -> Span {
    Span::test_data()
}

pub fn rec(cols: Vec<&str>, vals: Vec<Value>, span: Span) -> Value {
    Value::record(
        Record::from_raw_cols_vals(
            cols.into_iter().map(str::to_owned).collect(),
            vals,
            span,
            span,
        )
        .unwrap(),
        span,
    )
}
