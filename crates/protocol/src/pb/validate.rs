use prost::{
    DecodeError, Message,
    bytes::{Buf, BufMut},
    encoding::{DecodeContext, WireType, skip_field, string},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValidateRequest {
    pub overrides: Vec<String>,
    pub source: Option<validate_request::Source>,
}

pub mod validate_request {
    #[derive(Clone, PartialEq, prost::Oneof)]
    pub enum Source {
        #[prost(string, tag = "1")]
        ConfigYaml(String),
        #[prost(message, tag = "4")]
        Composition(crate::pb::Composition),
    }
}

use validate_request::Source;

impl Message for ValidateRequest {
    fn encode_raw(&self, buffer: &mut impl BufMut) {
        if let Some(source @ Source::ConfigYaml(_)) = &self.source {
            source.encode(buffer);
        }
        string::encode_repeated(2, &self.overrides, buffer);
        if let Some(source @ Source::Composition(_)) = &self.source {
            source.encode(buffer);
        }
    }

    fn merge_field(
        &mut self,
        tag: u32,
        wire: WireType,
        buffer: &mut impl Buf,
        context: DecodeContext,
    ) -> Result<(), DecodeError> {
        match tag {
            1 | 4 => Source::merge(&mut self.source, tag, wire, buffer, context),
            2 => string::merge_repeated(wire, &mut self.overrides, buffer, context),
            _ => skip_field(wire, tag, buffer, context),
        }
    }

    fn encoded_len(&self) -> usize {
        string::encoded_len_repeated(2, &self.overrides)
            + self.source.as_ref().map_or(0, Source::encoded_len)
    }

    fn clear(&mut self) {
        self.overrides.clear();
        self.source = None;
    }
}
