//! Writing a file as a stream: the JSON is serialized straight into the output (compressed or
//! not) and the data after it is copied in from the document's own buffers, so a save holds no
//! copy of the file in memory besides what the caller's writer keeps.

use std::io::{self, Write};

use nodalia_gzip::Gz;

/// The output of a save: plain, or gzip ([`Gz`]).
pub(crate) enum Out<W: Write> {
    Plain(W),
    Gz(Box<Gz<W>>),
}

impl<W: Write> Out<W> {
    /// What is written next is compressed already (JPEG, PNG…) or not ([`Gz::packed`]).
    pub(crate) fn packed(&mut self, packed: bool) -> io::Result<()> {
        match self {
            Out::Plain(_) => Ok(()),
            Out::Gz(gz) => gz.packed(packed),
        }
    }

    /// Bytes written so far (before compression).
    pub(crate) fn written(&self) -> Option<u64> {
        match self {
            Out::Plain(_) => None,
            Out::Gz(gz) => Some(gz.written()),
        }
    }

    /// Everything written: the gzip trailer goes out, and the writer is flushed.
    pub(crate) fn finish(self) -> io::Result<()> {
        match self {
            Out::Plain(mut w) => w.flush(),
            Out::Gz(gz) => gz.finish(),
        }
    }
}

impl<W: Write> Write for Out<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Out::Plain(w) => w.write(buf),
            Out::Gz(gz) => gz.write(buf),
        }
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        match self {
            Out::Plain(w) => w.write_all(buf),
            Out::Gz(gz) => gz.write_all(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Out::Plain(w) => w.flush(),
            Out::Gz(gz) => gz.flush(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn mixed_stream_is_one_member_across_block_boundaries() -> io::Result<()> {
        let json = b"{\"layer\":42}\n".repeat(24000);
        let image = vec![0x1f; 65536];
        let tail = b"end";
        let expected = [json.as_slice(), image.as_slice(), tail].concat();

        let mut reference = Vec::new();
        for stride in [37, 1 << 20] {
            let mut output = Vec::new();
            let mut stream = Out::Gz(Box::new(Gz::new(&mut output)?));
            for chunk in json.chunks(stride) {
                stream.write_all(chunk)?;
            }
            assert_eq!(stream.written(), Some(json.len() as u64));
            stream.packed(true)?;
            stream.write_all(&image)?;
            stream.packed(false)?;
            stream.write_all(tail)?;
            assert_eq!(stream.written(), Some(expected.len() as u64));
            stream.finish()?;

            let mut reader = flate2::bufread::GzDecoder::new(output.as_slice());
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes)?;
            assert!(reader.into_inner().is_empty());
            assert!(bytes == expected);
            if reference.is_empty() {
                reference = output;
            } else {
                assert!(reference == output);
            }
        }
        Ok(())
    }
}
