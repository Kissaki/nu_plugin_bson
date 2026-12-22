use crate::BsonPlugin;
use crate::bson_to_nu::{bson_parse_error, convert_document};
use bson::{Document, RawDocument};
use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{
    Category, LabeledError, ListStream, PipelineData, Signals, Signature, Type, Value,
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
                let Some(mut reader) = byte_stream.reader() else {
                    return Ok(PipelineData::Empty);
                };

                let mut docs: Vec<Document> = Vec::new();
                while let Ok(doc) = Document::from_reader(reader.by_ref()) {
                    docs.push(doc);
                }

                let values = docs
                    .iter()
                    .map(|doc| convert_document(doc, call.head))
                    .collect::<Result<Vec<_>, LabeledError>>()?;

                let out_stream = ListStream::new(values.into_iter(), call.head, Signals::empty());
                Ok(PipelineData::ListStream(out_stream, None))
            }
            PipelineData::Value(value, pipeline_metadata) => match value {
                Value::Binary { val, .. } => {
                    let doc = RawDocument::from_bytes(&val)
                        .and_then(Document::try_from)
                        .map_err(|error| bson_parse_error(error, call.head))?;
                    let value = convert_document(&doc, call.head)?;

                    Ok(PipelineData::Value(value, pipeline_metadata))
                }
                value => Err(
                    LabeledError::new("Can only parse binary value as BSON").with_label(
                        format!("requires binary input; got {}", value.get_type()),
                        call.head,
                    ),
                ),
            },
            value => Err(
                LabeledError::new("Can only parse byte stream as BSON").with_label(
                    format!("requires binary input; got {}", value.get_type()),
                    call.head,
                ),
            ),
        }
    }
}
