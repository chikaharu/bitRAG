use std::io::Read;
use std::rc::Rc;

/// A simple status object used by `OuterReader`.
struct Status {
    /// Indicates whether the underlying stream has been read.
    has_read: bool,
}

/// `OuterReader` reads from a decoder and optionally shares a `Status` object.
struct OuterReader<'a> {
    /// The decoder that implements `Read`. It is boxed so that different
    /// concrete types can be used interchangeably.
    decoder: Box<dyn Read + 'a>,
    /// An optional shared status that can be used by multiple readers.
    status: Option<Rc<Status>>,
}

impl<'a> OuterReader<'a> {
    /// Creates a new `OuterReader` from any type that implements `Read`.
    fn new<R: Read + 'a>(reader: R) -> Self {
        Self {
            decoder: Box::new(reader),
            status: None,
        }
    }

    /// Attaches a shared `Status` object to the reader.
    fn with_status(mut self, status: Rc<Status>) -> Self {
        self.status = Some(status);
        self
    }

    /// Reads data into the provided buffer, returning the number of bytes read.
    ///
    /// This method forwards the call to the inner decoder and updates the
    /// shared status (if any) to indicate that a read operation occurred.
    fn read_into(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.decoder.read(buf)?;
        if let Some(ref status) = self.status {
            // In a real implementation we would mutate the status via interior
            // mutability (e.g., `RefCell`). For this minimal example we simply
            // ignore it, as the focus is on compiling without type‑parameter
            // errors.
            let _ = status.clone();
        }
        Ok(n)
    }
}

fn main() {
    // Example usage: read from an empty slice.
    let data: &[u8] = &[];
    let mut reader = OuterReader::new(data);
    let mut buffer = [0u8; 8];
    let _ = reader.read_into(&mut buffer);
}