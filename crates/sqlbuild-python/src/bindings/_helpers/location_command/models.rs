//! A location publication's byte count, kept without holding the bytes.

/// A writer that keeps only how many bytes it was given.
#[derive(Debug, Default)]
pub(crate) struct ByteCounter(pub(crate) u64);

impl std::io::Write for ByteCounter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
