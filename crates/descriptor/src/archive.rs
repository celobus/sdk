//! Reading a package's archive (`.tgz`) safely. Beside the files, a tar stream carries records about them: a name too
//! long for its header (GNU `L`, `K`) and extended headers (PAX `x`, `g`). A tar reader takes such a record into memory
//! whole, whatever length it claims, before its caller sees an entry: a few kilobytes that unpack to a gigabyte of
//! zeros would cost a gigabyte. [`Bounded`] stands between the decompressor and the tar reader and stops at the header
//! of a record over the limits, before its bytes are read. Everything that opens a package reads it through this.

use std::io::{self, Read};

use crate::Error;

/// The longest path of an entry, in bytes.
pub const MAX_PATH: usize = 4096;
/// The largest extended header (PAX): it may hold more than the path (times, extended attributes).
pub const MAX_RECORD: u64 = 64 << 10;
/// The most all such records weigh together.
pub const MAX_RECORDS: u64 = 64 << 20;
/// The most entries.
pub const MAX_ENTRIES: usize = 200_000;

const BLOCK: usize = 512;

/// Passes a tar stream on and stops it with an [`Error`] at what is over the limits ([`refusal`] gets it back from the
/// reader's error).
pub struct Bounded<R> {
    inner: R,
    /// the header being read, and how much of it is there
    header: [u8; BLOCK],
    filled: usize,
    /// what is left of the entry's data and padding
    skip: u64,
    /// an extended header's content while it is read, and what is left of it
    pax: Vec<u8>,
    pax_left: u64,
    entries: usize,
    records: u64,
    /// an empty block ends the archive; what follows is nobody's
    ended: bool,
}

impl<R: Read> Bounded<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            header: [0; BLOCK],
            filled: 0,
            skip: 0,
            pax: vec![],
            pax_left: 0,
            entries: 0,
            records: 0,
            ended: false,
        }
    }

    fn look(&mut self, mut bytes: &[u8]) -> Result<(), Error> {
        while !bytes.is_empty() && !self.ended {
            if self.skip > 0 {
                let n = self.skip.min(bytes.len() as u64) as usize;
                if self.pax_left > 0 {
                    let k = self.pax_left.min(n as u64) as usize;
                    self.pax.extend_from_slice(&bytes[..k]);
                    self.pax_left -= k as u64;
                    if self.pax_left == 0 {
                        extended(&std::mem::take(&mut self.pax))?;
                    }
                }
                self.skip -= n as u64;
                bytes = &bytes[n..];
                continue;
            }
            let n = (BLOCK - self.filled).min(bytes.len());
            self.header[self.filled..self.filled + n].copy_from_slice(&bytes[..n]);
            self.filled += n;
            bytes = &bytes[n..];
            if self.filled == BLOCK {
                self.filled = 0;
                self.entry()?;
            }
        }
        Ok(())
    }

    /// A whole header.
    fn entry(&mut self) -> Result<(), Error> {
        if self.header.iter().all(|b| *b == 0) {
            self.ended = true;
            return Ok(());
        }
        let size = size(&self.header[124..136])?;
        let kind = self.header[156];
        let record = matches!(kind, b'L' | b'K' | b'x' | b'g');
        if record {
            // a long name ends with a zero byte
            if matches!(kind, b'L' | b'K') && size > MAX_PATH as u64 + 1 {
                return Err(long_path(size - 1));
            }
            if size > MAX_RECORD {
                return Err(Error::new(
                    "E_ARCHIVE_RECORD",
                    "",
                    format!(
                        "an extended header of {size} bytes; at most {} KiB",
                        MAX_RECORD >> 10
                    ),
                ));
            }
            self.records += size;
            if self.records > MAX_RECORDS {
                return Err(Error::new(
                    "E_ARCHIVE_RECORD",
                    "",
                    format!(
                        "long names and extended headers of more than {} MiB together",
                        MAX_RECORDS >> 20
                    ),
                ));
            }
            if matches!(kind, b'x' | b'g') {
                self.pax_left = size;
            }
        }
        // a reader follows a sparse file's map through more headers, which this one does not
        if kind == b'S' {
            return Err(Error::new(
                "E_ARCHIVE_ENTRY",
                name(&self.header[..100]),
                "only files and directories are allowed",
            ));
        }
        // `L`, `K` and `x` describe the entry after them
        if !matches!(kind, b'L' | b'K' | b'x') {
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err(Error::new(
                    "E_ARCHIVE_ENTRIES",
                    "",
                    format!("more than {MAX_ENTRIES} entries"),
                ));
            }
        }
        self.skip = size
            .checked_next_multiple_of(BLOCK as u64)
            .ok_or_else(broken_size)?;
        Ok(())
    }
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.look(&buf[..n]).map_err(io::Error::other)?;
        Ok(n)
    }
}

/// The refusal behind an error of reading a [`Bounded`] stream; `None`: the archive or the disk is at fault.
pub fn refusal(e: &io::Error) -> Option<&Error> {
    e.get_ref()?.downcast_ref()
}

fn long_path(bytes: u64) -> Error {
    Error::new(
        "E_ARCHIVE_PATH",
        "",
        format!("a path of {bytes} bytes; at most {MAX_PATH}"),
    )
}

fn broken_size() -> Error {
    Error::new("E_ARCHIVE", "", "an entry's size is not a number")
}

fn name(field: &[u8]) -> String {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// The size of a header as tar readers take it: octal text, or binary (its last 8 bytes) when the first bit is set.
fn size(field: &[u8]) -> Result<u64, Error> {
    if field[0] & 0x80 != 0 {
        let last = field.last_chunk::<8>().ok_or_else(broken_size)?;
        return Ok(u64::from_be_bytes(*last));
    }
    u64::from_str_radix(name(field).trim(), 8).map_err(|_| broken_size())
}

/// An extended header, `<length> <key>=<value>` lines. Its path has the limit every path has. A size in it would replace
/// the one of the entry's header, and the two sides of this stream could then disagree on where the next header is; it
/// exists for files over 8 GiB, which no package holds.
fn extended(content: &[u8]) -> Result<(), Error> {
    for line in content.split(|b| *b == b'\n') {
        let Some(space) = line.iter().position(|b| *b == b' ') else {
            continue;
        };
        let record = &line[space + 1..];
        if let Some(path) = record.strip_prefix(b"path=")
            && path.len() > MAX_PATH
        {
            return Err(long_path(path.len() as u64));
        }
        if record.starts_with(b"size=") {
            return Err(Error::new(
                "E_ARCHIVE_RECORD",
                "",
                "an extended header sets a file's size",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(kind: u8, size: u64) -> Vec<u8> {
        let mut h = vec![0u8; BLOCK];
        h[..4].copy_from_slice(b"name");
        h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
        h[156] = kind;
        h
    }

    fn entry(kind: u8, content: &[u8]) -> Vec<u8> {
        let mut e = header(kind, content.len() as u64);
        e.extend(content);
        e.resize(e.len().next_multiple_of(BLOCK), 0);
        e
    }

    fn pax(records: &[(&str, &str)]) -> Vec<u8> {
        let mut s = String::new();
        for (k, v) in records {
            let rest = format!(" {k}={v}\n").len();
            let mut n = rest + 1;
            while n != rest + n.to_string().len() {
                n = rest + n.to_string().len();
            }
            s += &format!("{n} {k}={v}\n");
        }
        s.into_bytes()
    }

    /// Reads the stream `step` bytes at a time: how far it came, and the code it was stopped with.
    fn read(stream: &[u8], step: usize) -> (usize, Option<&'static str>) {
        let mut b = Bounded::new(stream);
        let (mut buf, mut n) = (vec![0; step], 0);
        loop {
            match b.read(&mut buf) {
                Ok(0) => return (n, None),
                Ok(k) => n += k,
                Err(e) => return (n, Some(refusal(&e).expect("a refusal").code)),
            }
        }
    }

    #[test]
    fn an_ordinary_archive_passes_unchanged() {
        let long = "d/".repeat(MAX_PATH / 2 - 1) + "ab";
        assert_eq!(long.len(), MAX_PATH);
        let mut s = entry(b'g', &pax(&[("comment", "a commit")]));
        s.extend(entry(b'L', format!("{long}\0").as_bytes()));
        s.extend(entry(b'0', &[7; 1000]));
        s.extend(entry(b'x', &pax(&[("mtime", "1.5"), ("path", &long)])));
        s.extend(entry(b'0', b"size=1"));
        s.extend(entry(b'5', b""));
        // an empty block ends it, whatever follows
        s.extend([0; BLOCK]);
        s.extend(header(b'L', 1 << 30));
        for step in [1, 7, 512, 1000, 1 << 16] {
            assert_eq!(read(&s, step), (s.len(), None), "{step}");
        }
        let mut out = vec![];
        Bounded::new(&s[..]).read_to_end(&mut out).unwrap();
        assert_eq!(out, s);
    }

    #[test]
    fn a_record_over_the_limits_is_refused_at_its_header() {
        for kind in *b"LKxg" {
            let mut s = entry(b'0', b"file");
            let at = s.len();
            s.extend(header(kind, 1 << 30));
            s.extend([b'a'; 4096]);
            let want = if matches!(kind, b'L' | b'K') {
                "E_ARCHIVE_PATH"
            } else {
                "E_ARCHIVE_RECORD"
            };
            // the block with the header is never passed on
            assert_eq!(read(&s, BLOCK), (at, Some(want)), "{}", kind as char);
        }
        // the binary form of a size
        let mut h = header(b'x', 0);
        h[124..136].copy_from_slice(&[0x80, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0]);
        assert_eq!(read(&h, BLOCK).1, Some("E_ARCHIVE_RECORD"));
        h[124..136].copy_from_slice(&[0xff; 12]);
        h[156] = b'0';
        assert_eq!(read(&h, BLOCK).1, Some("E_ARCHIVE"));
    }

    #[test]
    fn long_paths_sizes_and_sparse_files_are_refused() {
        let long = "a".repeat(MAX_PATH + 1);
        let of = |s: Vec<u8>| read(&s, 100).1;
        assert_eq!(
            of(entry(b'L', format!("{long}\0").as_bytes())),
            Some("E_ARCHIVE_PATH")
        );
        assert_eq!(
            of(entry(b'x', &pax(&[("mtime", "1"), ("path", &long)]))),
            Some("E_ARCHIVE_PATH")
        );
        assert_eq!(
            of(entry(b'x', &pax(&[("size", "1")]))),
            Some("E_ARCHIVE_RECORD")
        );
        assert_eq!(of(header(b'S', 0)), Some("E_ARCHIVE_ENTRY"));
    }

    #[test]
    fn entries_and_records_are_counted() {
        let one = header(b'5', 0);
        assert_eq!(read(&one.repeat(MAX_ENTRIES), 1 << 16).1, None);
        assert_eq!(
            read(&one.repeat(MAX_ENTRIES + 1), 1 << 16).1,
            Some("E_ARCHIVE_ENTRIES")
        );
        let record = entry(b'g', &vec![b'a'; MAX_RECORD as usize]);
        let n = (MAX_RECORDS / MAX_RECORD) as usize;
        assert_eq!(read(&record.repeat(n), 1 << 16).1, None);
        assert_eq!(
            read(&record.repeat(n + 1), 1 << 16).1,
            Some("E_ARCHIVE_RECORD")
        );
    }
}
