use crate::BsonPlugin;
use crate::bson_to_nu::convert_document;
use bson::Document;
use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{
    Category, LabeledError, ListStream, PipelineData, Reader, Signals, Signature, Type, Value,
};
use std::io::Read;

pub struct FromBson;

impl PluginCommand for FromBson {
    type Plugin = BsonPlugin;

    fn name(&self) -> &str {
        "from bson"
    }

    fn signature(&self) -> Signature {
        Signature::build(PluginCommand::name(self))
            .category(Category::Formats)
            .input_output_type(Type::Binary, Type::Any)
    }

    fn description(&self) -> &str {
        "Convert from BSON (binary JSON)"
    }

    fn run(
        &self,
        _plugin: &Self::Plugin,
        _engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        match input {
            PipelineData::Empty => Ok(input),
            PipelineData::ByteStream(byte_stream, _pipeline_metadata) => {
                let mut reader: Reader = byte_stream.reader().unwrap();

                let mut docs: Vec<Document> = Vec::new();
                while let Ok(doc) = Document::from_reader(reader.by_ref()) {
                    docs.push(doc);
                }

                let values = docs
                    .iter()
                    .map(|doc| convert_document(doc, call.head))
                    .collect::<Vec<_>>();

                let out_stream = ListStream::new(values.into_iter(), call.head, Signals::empty());
                Ok(PipelineData::ListStream(out_stream, None))
            }
            PipelineData::Value(value, _pipeline_metadata) => match value {
                Value::Binary { val, .. } => {
                    match bson::RawDocumentBuf::from_bytes(val.to_vec()) {
                        Ok(doc_buf) => match bson::Document::try_from(doc_buf) {
                            Ok(doc) => {
                                let value = convert_document(&doc, call.head);
                                let b = PipelineData::Value(value, _pipeline_metadata);
                                Ok(b)
                            }
                            Err(e) => Err(LabeledError::new("Failed to parse BSON")
                                .with_label(format!("BSON parsing error: {}", e), call.head)),
                        },
                        Err(e) => Err(LabeledError::new("Failed to parse BSON")
                            .with_label(format!("BSON parsing error: {}", e), call.head)),
                    }
                    //let a = crate::bson_to_nu::convert_binary(&val);
                    // let b = PipelineData::Value(doc, Span::unknown());
                    // Ok(b)
                }
                _ => Err(
                    LabeledError::new("Can only parse binary value as BSON").with_label(
                        format!("requires binary input; got {}", value.get_type()),
                        call.head,
                    ),
                ),
            },
            _ => Err(
                LabeledError::new("Can only parse byte stream as BSON").with_label(
                    format!("requires binary input; got {}", input.get_type()),
                    call.head,
                ),
            ),
        }
    }
}
