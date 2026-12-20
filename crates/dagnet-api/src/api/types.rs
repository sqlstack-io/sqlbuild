//! Compound API types.

/// A JSON parser over a gzip request body that stops past its decompressed-size bound.
pub type GzipJsonDeserializer<'body, 'reader> = serde_json::Deserializer<
    serde_json::de::IoRead<
        std::io::BufReader<
            &'reader mut crate::api::models::BoundedReader<
                flate2::read::MultiGzDecoder<&'body [u8]>,
            >,
        >,
    >,
>;
