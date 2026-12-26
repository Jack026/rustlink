//! Streaming PKZIP / ZIP64 (`STORE` method `0`, flag `0x0808`, IEEE 802.3 CRC-32) over HTTP/1.1
//! `Transfer-Encoding: chunked` with bounded `1 MiB` RAM.

use rustlink_storage::BatchSourceItem;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Write};

const CHUNK_BUF_CAP: usize = 1024 * 1024;
const ZIP_METHOD_STORE: u16 = 0;
const ZIP_FLAGS_DD_UTF8: u16 = 0x0808;
const ZIP_VERSION_STANDARD: u16 = 20;
const ZIP_VERSION_ZIP64: u16 = 45;
const ZIP64_U32_MAX: u64 = 0xFFFF_FFFF;
const ZIP64_U16_MAX: usize = 0xFFFF;

const SIG_LOCAL_FILE_HEADER: u32 = 0x0403_4b50;
const SIG_DATA_DESCRIPTOR: u32 = 0x0807_4b50;
const SIG_CENTRAL_DIR_HEADER: u32 = 0x0201_4b50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4b50;
const SIG_ZIP64_EOCD_LOCATOR: u32 = 0x0706_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const EXTRA_ID_ZIP64: u16 = 0x0001;

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0usize;
        while j < 8 {
            if (c & 1) != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            j += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// Computes incremental IEEE 802.3 CRC-32 (`0xEDB88320`).
pub(crate) fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        let idx = usize::from((crc as u8) ^ b);
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
    }
    !crc
}

/// Disambiguates colliding ZIP entry relative paths case-insensitively (`stem (1).ext`).
pub(crate) struct ZipNameDeduper {
    seen_lower: HashSet<String>,
}

impl ZipNameDeduper {
    pub(crate) fn new() -> Self {
        Self {
            seen_lower: HashSet::new(),
        }
    }

    pub(crate) fn next_unique(&mut self, raw_rel: &str) -> String {
        let lower = raw_rel.to_ascii_lowercase();
        if self.seen_lower.insert(lower) {
            return raw_rel.to_owned();
        }
        let (dir_prefix, file_name) = match raw_rel.rfind('/') {
            Some(idx) => (&raw_rel[..=idx], &raw_rel[idx.saturating_add(1)..]),
            None => ("", raw_rel),
        };
        let (stem, ext) = match file_name.rfind('.') {
            Some(idx) if idx > 0 => (&file_name[..idx], &file_name[idx..]),
            _ => (file_name, ""),
        };
        for n in 1..=100_000u32 {
            let candidate = format!("{dir_prefix}{stem} ({n}){ext}");
            if self.seen_lower.insert(candidate.to_ascii_lowercase()) {
                return candidate;
            }
        }
        raw_rel.to_owned()
    }
}

/// Wraps an underlying `Write` stream as HTTP/1.1 `Transfer-Encoding: chunked`.
pub(crate) struct ChunkedHttpWriter<W: Write> {
    inner: W,
    finished: bool,
}

impl<W: Write> ChunkedHttpWriter<W> {
    pub(crate) fn new(inner: W) -> Self {
        Self {
            inner,
            finished: false,
        }
    }

    pub(crate) fn finish(mut self) -> io::Result<()> {
        if !self.finished {
            self.finished = true;
            self.inner.write_all(b"0\r\n\r\n")?;
            self.inner.flush()?;
        }
        Ok(())
    }
}

impl<W: Write> Write for ChunkedHttpWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let hdr = format!("{:x}\r\n", buf.len());
        self.inner.write_all(hdr.as_bytes())?;
        self.inner.write_all(buf)?;
        self.inner.write_all(b"\r\n")?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct CentralDirRecord {
    name_utf8: Vec<u8>,
    crc32: u32,
    size: u64,
    local_header_offset: u64,
    zip64_entry: bool,
}

struct CountingWriter<W: Write> {
    inner: W,
    bytes_written: u64,
}

impl<W: Write> CountingWriter<W> {
    fn new(inner: W, base_offset: u64) -> Self {
        Self {
            inner,
            bytes_written: base_offset,
        }
    }

    fn write_bytes(&mut self, data: &[u8]) -> io::Result<()> {
        self.inner.write_all(data)?;
        let len_u64 = u64::try_from(data.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "slice too large"))?;
        self.bytes_written = self
            .bytes_written
            .checked_add(len_u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "ZIP offset overflow"))?;
        Ok(())
    }
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) trait ZipInputSource {
    fn relative_path(&self) -> String;
    fn size_hint(&self) -> io::Result<u64>;
    fn open_reader(&self) -> io::Result<Box<dyn Read + '_>>;
}

impl ZipInputSource for BatchSourceItem {
    fn relative_path(&self) -> String {
        self.relative_path.as_unix_string()
    }

    fn size_hint(&self) -> io::Result<u64> {
        Ok(File::open(&self.disk_path)?.metadata()?.len())
    }

    fn open_reader(&self) -> io::Result<Box<dyn Read + '_>> {
        Ok(Box::new(File::open(&self.disk_path)?))
    }
}

/// Streams a complete PKZIP / ZIP64 (`STORE`, `0x0808`, real CRC-32) archive for `items` over
/// HTTP/1.1 `Transfer-Encoding: chunked` using at most `1 MiB` of streaming I/O buffer RAM.
pub(crate) fn stream_zip_chunked<W: Write>(
    writer: W,
    items: &[BatchSourceItem],
) -> io::Result<u64> {
    let mut chunked = ChunkedHttpWriter::new(writer);
    let total = write_zip_archive(&mut chunked, items, 0)?;
    chunked.finish()?;
    Ok(total)
}

pub(crate) fn write_zip_archive<W: Write, S: ZipInputSource>(
    writer: W,
    items: &[S],
    initial_offset: u64,
) -> io::Result<u64> {
    let mut cw = CountingWriter::new(writer, initial_offset);
    let mut deduper = ZipNameDeduper::new();
    let mut records: Vec<CentralDirRecord> = Vec::with_capacity(items.len());
    let mut io_buf = vec![0u8; CHUNK_BUF_CAP];
    let mut any_entry_zip64 = false;

    for item in items {
        let unique_rel = deduper.next_unique(&item.relative_path());
        let name_utf8 = unique_rel.into_bytes();
        let name_len = u16::try_from(name_utf8.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "ZIP entry name exceeds 64 KiB")
        })?;

        let local_header_offset = cw.bytes_written;
        let expected_size = item.size_hint()?;
        let entry_zip64 = expected_size >= ZIP64_U32_MAX || local_header_offset >= ZIP64_U32_MAX;
        if entry_zip64 {
            any_entry_zip64 = true;
        }

        let mut local_hdr = Vec::with_capacity(64usize.saturating_add(name_utf8.len()));
        push_u32(&mut local_hdr, SIG_LOCAL_FILE_HEADER);
        push_u16(
            &mut local_hdr,
            if entry_zip64 {
                ZIP_VERSION_ZIP64
            } else {
                ZIP_VERSION_STANDARD
            },
        );
        push_u16(&mut local_hdr, ZIP_FLAGS_DD_UTF8);
        push_u16(&mut local_hdr, ZIP_METHOD_STORE);
        push_u16(&mut local_hdr, 0); // mod time
        push_u16(&mut local_hdr, 0x5421); // mod date (2022-01-01)
        push_u32(&mut local_hdr, 0); // crc32 in Data Descriptor
        if entry_zip64 {
            push_u32(&mut local_hdr, u32::MAX);
            push_u32(&mut local_hdr, u32::MAX);
            push_u16(&mut local_hdr, name_len);
            push_u16(&mut local_hdr, 20); // 2 + 2 + 8 + 8
            local_hdr.extend_from_slice(&name_utf8);
            push_u16(&mut local_hdr, EXTRA_ID_ZIP64);
            push_u16(&mut local_hdr, 16);
            push_u64(&mut local_hdr, 0);
            push_u64(&mut local_hdr, 0);
        } else {
            push_u32(&mut local_hdr, 0);
            push_u32(&mut local_hdr, 0);
            push_u16(&mut local_hdr, name_len);
            push_u16(&mut local_hdr, 0);
            local_hdr.extend_from_slice(&name_utf8);
        }
        cw.write_bytes(&local_hdr)?;

        let mut reader = item.open_reader()?;
        let mut crc = 0u32;
        let mut actual_size = 0u64;
        loop {
            let n = reader.read(&mut io_buf)?;
            if n == 0 {
                break;
            }
            crc = crc32_update(crc, &io_buf[..n]);
            cw.write_bytes(&io_buf[..n])?;
            let n_u64 = u64::try_from(n)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "read size overflow"))?;
            actual_size = actual_size
                .checked_add(n_u64)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "entry size overflow"))?;
        }
        if !entry_zip64 && actual_size >= ZIP64_U32_MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "entry grew past 4 GiB during ZIP stream",
            ));
        }

        let mut dd = Vec::with_capacity(24);
        push_u32(&mut dd, SIG_DATA_DESCRIPTOR);
        push_u32(&mut dd, crc);
        if entry_zip64 {
            push_u64(&mut dd, actual_size);
            push_u64(&mut dd, actual_size);
        } else {
            let sz32 = u32::try_from(actual_size)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "u32 size overflow"))?;
            push_u32(&mut dd, sz32);
            push_u32(&mut dd, sz32);
        }
        cw.write_bytes(&dd)?;

        records.push(CentralDirRecord {
            name_utf8,
            crc32: crc,
            size: actual_size,
            local_header_offset,
            zip64_entry: entry_zip64,
        });
    }

    let cd_offset = cw.bytes_written;
    for rec in &records {
        let name_len = u16::try_from(rec.name_utf8.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "ZIP entry name exceeds 64 KiB")
        })?;
        let need_size64 = rec.size >= ZIP64_U32_MAX;
        let need_off64 = rec.local_header_offset >= ZIP64_U32_MAX;
        let mut extra = Vec::with_capacity(28);
        if need_size64 || need_off64 {
            let payload_len = (if need_size64 { 16u16 } else { 0u16 })
                .saturating_add(if need_off64 { 8u16 } else { 0u16 });
            push_u16(&mut extra, EXTRA_ID_ZIP64);
            push_u16(&mut extra, payload_len);
            if need_size64 {
                push_u64(&mut extra, rec.size);
                push_u64(&mut extra, rec.size);
            }
            if need_off64 {
                push_u64(&mut extra, rec.local_header_offset);
            }
        }
        let extra_len = u16::try_from(extra.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "ZIP extra field too large"))?;
        let ver = if rec.zip64_entry || need_size64 || need_off64 {
            ZIP_VERSION_ZIP64
        } else {
            ZIP_VERSION_STANDARD
        };
        let comp32 = if need_size64 {
            u32::MAX
        } else {
            u32::try_from(rec.size).unwrap_or(u32::MAX)
        };
        let off32 = if need_off64 {
            u32::MAX
        } else {
            u32::try_from(rec.local_header_offset).unwrap_or(u32::MAX)
        };

        let mut cd = Vec::with_capacity(
            46usize
                .saturating_add(rec.name_utf8.len())
                .saturating_add(extra.len()),
        );
        push_u32(&mut cd, SIG_CENTRAL_DIR_HEADER);
        push_u16(&mut cd, ver);
        push_u16(&mut cd, ver);
        push_u16(&mut cd, ZIP_FLAGS_DD_UTF8);
        push_u16(&mut cd, ZIP_METHOD_STORE);
        push_u16(&mut cd, 0);
        push_u16(&mut cd, 0x5421);
        push_u32(&mut cd, rec.crc32);
        push_u32(&mut cd, comp32);
        push_u32(&mut cd, comp32);
        push_u16(&mut cd, name_len);
        push_u16(&mut cd, extra_len);
        push_u16(&mut cd, 0); // comment len
        push_u16(&mut cd, 0); // disk start
        push_u16(&mut cd, 0); // internal attrs
        push_u32(&mut cd, 0); // external attrs
        push_u32(&mut cd, off32);
        cd.extend_from_slice(&rec.name_utf8);
        cd.extend_from_slice(&extra);
        cw.write_bytes(&cd)?;
    }

    let cd_end = cw.bytes_written;
    let cd_size = cd_end.saturating_sub(cd_offset);
    let count = records.len();
    let need_zip64_eocd = any_entry_zip64
        || count >= ZIP64_U16_MAX
        || cd_size >= ZIP64_U32_MAX
        || cd_offset >= ZIP64_U32_MAX;

    if need_zip64_eocd {
        let zip64_eocd_offset = cw.bytes_written;
        let count_u64 = u64::try_from(count)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "entry count overflow"))?;
        let mut z64 = Vec::with_capacity(56);
        push_u32(&mut z64, SIG_ZIP64_EOCD);
        push_u64(&mut z64, 44);
        push_u16(&mut z64, ZIP_VERSION_ZIP64);
        push_u16(&mut z64, ZIP_VERSION_ZIP64);
        push_u32(&mut z64, 0);
        push_u32(&mut z64, 0);
        push_u64(&mut z64, count_u64);
        push_u64(&mut z64, count_u64);
        push_u64(&mut z64, cd_size);
        push_u64(&mut z64, cd_offset);
        cw.write_bytes(&z64)?;

        let mut loc = Vec::with_capacity(20);
        push_u32(&mut loc, SIG_ZIP64_EOCD_LOCATOR);
        push_u32(&mut loc, 0);
        push_u64(&mut loc, zip64_eocd_offset);
        push_u32(&mut loc, 1);
        cw.write_bytes(&loc)?;
    }

    let count16 = if count >= ZIP64_U16_MAX {
        u16::MAX
    } else {
        u16::try_from(count).unwrap_or(u16::MAX)
    };
    let cd_size32 = if cd_size >= ZIP64_U32_MAX {
        u32::MAX
    } else {
        u32::try_from(cd_size).unwrap_or(u32::MAX)
    };
    let cd_offset32 = if cd_offset >= ZIP64_U32_MAX {
        u32::MAX
    } else {
        u32::try_from(cd_offset).unwrap_or(u32::MAX)
    };

    let mut eocd = Vec::with_capacity(22);
    push_u32(&mut eocd, SIG_EOCD);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, count16);
    push_u16(&mut eocd, count16);
    push_u32(&mut eocd, cd_size32);
    push_u32(&mut eocd, cd_offset32);
    push_u16(&mut eocd, 0);
    cw.write_bytes(&eocd)?;
    cw.inner.flush()?;
    Ok(cw.bytes_written.saturating_sub(initial_offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlink_core::SafeRelativePath;

    struct MemSource {
        rel: String,
        data: Vec<u8>,
    }

    impl ZipInputSource for MemSource {
        fn relative_path(&self) -> String {
            self.rel.clone()
        }

        fn size_hint(&self) -> io::Result<u64> {
            Ok(u64::try_from(self.data.len()).unwrap_or(0))
        }

        fn open_reader(&self) -> io::Result<Box<dyn Read + '_>> {
            Ok(Box::new(self.data.as_slice()))
        }
    }

    fn read_u16(b: &[u8], off: usize) -> u16 {
        u16::from_le_bytes([b[off], b[off.saturating_add(1)]])
    }

    fn read_u32(b: &[u8], off: usize) -> u32 {
        u32::from_le_bytes([
            b[off],
            b[off.saturating_add(1)],
            b[off.saturating_add(2)],
            b[off.saturating_add(3)],
        ])
    }

    fn read_u64(b: &[u8], off: usize) -> u64 {
        u64::from_le_bytes([
            b[off],
            b[off.saturating_add(1)],
            b[off.saturating_add(2)],
            b[off.saturating_add(3)],
            b[off.saturating_add(4)],
            b[off.saturating_add(5)],
            b[off.saturating_add(6)],
            b[off.saturating_add(7)],
        ])
    }

    fn decode_http_chunked(mut raw: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let pos = raw
                .windows(2)
                .position(|w| w == b"\r\n")
                .unwrap_or(raw.len());
            let line = std::str::from_utf8(&raw[..pos]).unwrap_or("");
            let len = usize::from_str_radix(line.trim(), 16).unwrap_or(0);
            raw = &raw[pos.saturating_add(2)..];
            if len == 0 {
                break;
            }
            out.extend_from_slice(&raw[..len]);
            raw = &raw[len.saturating_add(2)..];
        }
        out
    }

    #[test]
    fn crc32_matches_ieee802_3() {
        assert_eq!(crc32_update(0, b"123456789"), 0xCBF4_3926);
        let partial = crc32_update(0, b"12345");
        assert_eq!(crc32_update(partial, b"6789"), 0xCBF4_3926);
        assert_eq!(crc32_update(0, b""), 0);
    }

    #[test]
    fn case_insensitive_duplicate_entry_disambiguation() {
        let mut dedup = ZipNameDeduper::new();
        assert_eq!(dedup.next_unique("Docs/Report.pdf"), "Docs/Report.pdf");
        assert_eq!(dedup.next_unique("docs/report.pdf"), "docs/report (1).pdf");
        assert_eq!(dedup.next_unique("DOCS/REPORT.PDF"), "DOCS/REPORT (2).PDF");
        assert_eq!(dedup.next_unique(".env"), ".env");
        assert_eq!(dedup.next_unique(".env"), ".env (1)");
    }

    #[test]
    fn standard_pkzip_chunked_roundtrip_verifies_headers_and_crc32() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("rustlink-zip-std-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a"))?;
        std::fs::create_dir_all(root.join("b"))?;
        let f1 = root.join("a").join("hello.txt");
        let f2 = root.join("b").join("Hello.txt");
        let f3 = root.join("a").join("empty.bin");
        std::fs::write(&f1, b"Hello RustLink ZIP!")?;
        std::fs::write(&f2, b"Second case-collision payload")?;
        std::fs::write(&f3, b"")?;

        let items = vec![
            BatchSourceItem {
                disk_path: f1,
                relative_path: SafeRelativePath::parse("Shared/hello.txt")
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.message))?,
                size_bytes: 19,
            },
            BatchSourceItem {
                disk_path: f2,
                relative_path: SafeRelativePath::parse("Shared/Hello.txt")
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.message))?,
                size_bytes: 29,
            },
            BatchSourceItem {
                disk_path: f3,
                relative_path: SafeRelativePath::parse("Shared/empty.bin")
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.message))?,
                size_bytes: 0,
            },
        ];

        let mut chunked_bytes = Vec::new();
        stream_zip_chunked(&mut chunked_bytes, &items)?;
        let zip = decode_http_chunked(&chunked_bytes);

        let eocd_off = zip.len().saturating_sub(22);
        assert_eq!(read_u32(&zip, eocd_off), SIG_EOCD);
        assert_eq!(read_u16(&zip, eocd_off.saturating_add(8)), 3);
        assert_eq!(read_u16(&zip, eocd_off.saturating_add(10)), 3);
        let cd_size = usize::try_from(read_u32(&zip, eocd_off.saturating_add(12))).unwrap_or(0);
        let cd_off = usize::try_from(read_u32(&zip, eocd_off.saturating_add(16))).unwrap_or(0);
        assert_eq!(cd_off.saturating_add(cd_size), eocd_off);

        let mut pos = cd_off;
        let expected_names = [
            "Shared/hello.txt",
            "Shared/Hello (1).txt",
            "Shared/empty.bin",
        ];
        let expected_payloads: [&[u8]; 3] = [
            b"Hello RustLink ZIP!",
            b"Second case-collision payload",
            b"",
        ];
        for idx in 0..3 {
            assert_eq!(read_u32(&zip, pos), SIG_CENTRAL_DIR_HEADER);
            assert_eq!(read_u16(&zip, pos.saturating_add(6)), ZIP_VERSION_STANDARD);
            assert_eq!(read_u16(&zip, pos.saturating_add(8)), ZIP_FLAGS_DD_UTF8);
            assert_eq!(read_u16(&zip, pos.saturating_add(10)), ZIP_METHOD_STORE);
            let crc = read_u32(&zip, pos.saturating_add(16));
            let comp = read_u32(&zip, pos.saturating_add(20));
            let uncomp = read_u32(&zip, pos.saturating_add(24));
            let nlen = usize::from(read_u16(&zip, pos.saturating_add(28)));
            let elen = usize::from(read_u16(&zip, pos.saturating_add(30)));
            let clen = usize::from(read_u16(&zip, pos.saturating_add(32)));
            let lhoff = usize::try_from(read_u32(&zip, pos.saturating_add(42))).unwrap_or(0);
            let name_start = pos.saturating_add(46);
            let name = std::str::from_utf8(&zip[name_start..name_start.saturating_add(nlen)])
                .unwrap_or("");
            assert_eq!(name, expected_names[idx]);
            assert_eq!(crc, crc32_update(0, expected_payloads[idx]));
            assert_eq!(
                usize::try_from(comp).unwrap_or(0),
                expected_payloads[idx].len()
            );
            assert_eq!(comp, uncomp);

            // Verify local file header + payload + 16-byte Data Descriptor
            assert_eq!(read_u32(&zip, lhoff), SIG_LOCAL_FILE_HEADER);
            assert_eq!(
                read_u16(&zip, lhoff.saturating_add(4)),
                ZIP_VERSION_STANDARD
            );
            assert_eq!(read_u16(&zip, lhoff.saturating_add(6)), ZIP_FLAGS_DD_UTF8);
            let lh_nlen = usize::from(read_u16(&zip, lhoff.saturating_add(26)));
            let lh_elen = usize::from(read_u16(&zip, lhoff.saturating_add(28)));
            let data_start = lhoff
                .saturating_add(30)
                .saturating_add(lh_nlen)
                .saturating_add(lh_elen);
            let data_end = data_start.saturating_add(expected_payloads[idx].len());
            assert_eq!(&zip[data_start..data_end], expected_payloads[idx]);
            assert_eq!(read_u32(&zip, data_end), SIG_DATA_DESCRIPTOR);
            assert_eq!(read_u32(&zip, data_end.saturating_add(4)), crc);
            assert_eq!(
                usize::try_from(read_u32(&zip, data_end.saturating_add(8))).unwrap_or(0),
                expected_payloads[idx].len()
            );

            pos = name_start
                .saturating_add(nlen)
                .saturating_add(elen)
                .saturating_add(clen);
        }
        assert_eq!(pos, eocd_off);
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn zip64_triggered_for_65535_entries_and_high_offsets() -> io::Result<()> {
        // 1. >= 65535 entries triggers ZIP64 EOCD + ZIP64 EOCD Locator
        let many: Vec<MemSource> = (0..65_536usize)
            .map(|i| MemSource {
                rel: format!("f_{i}.txt"),
                data: Vec::new(),
            })
            .collect();
        let mut out = Vec::new();
        write_zip_archive(&mut out, &many, 0)?;

        let eocd_off = out.len().saturating_sub(22);
        assert_eq!(read_u32(&out, eocd_off), SIG_EOCD);
        assert_eq!(read_u16(&out, eocd_off.saturating_add(8)), u16::MAX);
        assert_eq!(read_u16(&out, eocd_off.saturating_add(10)), u16::MAX);

        let loc_off = eocd_off.saturating_sub(20);
        assert_eq!(read_u32(&out, loc_off), SIG_ZIP64_EOCD_LOCATOR);
        let z64_off = usize::try_from(read_u64(&out, loc_off.saturating_add(8))).unwrap_or(0);
        assert_eq!(z64_off.saturating_add(56), loc_off);
        assert_eq!(read_u32(&out, z64_off), SIG_ZIP64_EOCD);
        assert_eq!(read_u64(&out, z64_off.saturating_add(24)), 65_536);
        assert_eq!(read_u64(&out, z64_off.saturating_add(32)), 65_536);

        // 2. Entry at offset >= 4 GiB triggers version=45, 0x0001 extra, and 24-byte Data Descriptor
        let base: u64 = 0x1_0000_0000;
        let big_off_items = vec![MemSource {
            rel: "after4g.txt".to_owned(),
            data: b"zip64-payload".to_vec(),
        }];
        let mut z64_out = Vec::new();
        write_zip_archive(&mut z64_out, &big_off_items, base)?;

        assert_eq!(read_u32(&z64_out, 0), SIG_LOCAL_FILE_HEADER);
        assert_eq!(read_u16(&z64_out, 4), ZIP_VERSION_ZIP64);
        assert_eq!(read_u16(&z64_out, 6), ZIP_FLAGS_DD_UTF8);
        let nlen = usize::from(read_u16(&z64_out, 26));
        let elen = usize::from(read_u16(&z64_out, 28));
        assert_eq!(elen, 20);
        let extra_off = 30usize.saturating_add(nlen);
        assert_eq!(read_u16(&z64_out, extra_off), EXTRA_ID_ZIP64);
        let dd_off = extra_off.saturating_add(elen).saturating_add(13);
        assert_eq!(read_u32(&z64_out, dd_off), SIG_DATA_DESCRIPTOR);
        assert_eq!(
            read_u32(&z64_out, dd_off.saturating_add(4)),
            crc32_update(0, b"zip64-payload")
        );
        assert_eq!(read_u64(&z64_out, dd_off.saturating_add(8)), 13);
        assert_eq!(read_u64(&z64_out, dd_off.saturating_add(16)), 13);

        let cd_off = dd_off.saturating_add(24);
        assert_eq!(read_u32(&z64_out, cd_off), SIG_CENTRAL_DIR_HEADER);
        assert_eq!(
            read_u16(&z64_out, cd_off.saturating_add(6)),
            ZIP_VERSION_ZIP64
        );
        assert_eq!(read_u32(&z64_out, cd_off.saturating_add(42)), u32::MAX);
        let cd_nlen = usize::from(read_u16(&z64_out, cd_off.saturating_add(28)));
        let cd_elen = usize::from(read_u16(&z64_out, cd_off.saturating_add(30)));
        assert_eq!(cd_elen, 12);
        let cd_extra_off = cd_off.saturating_add(46).saturating_add(cd_nlen);
        assert_eq!(read_u16(&z64_out, cd_extra_off), EXTRA_ID_ZIP64);
        assert_eq!(read_u64(&z64_out, cd_extra_off.saturating_add(4)), base);

        let e2_off = z64_out.len().saturating_sub(22);
        let l2_off = e2_off.saturating_sub(20);
        let z2_off = l2_off.saturating_sub(56);
        assert_eq!(read_u32(&z64_out, z2_off), SIG_ZIP64_EOCD);
        assert_eq!(read_u32(&z64_out, l2_off), SIG_ZIP64_EOCD_LOCATOR);
        assert_eq!(read_u32(&z64_out, e2_off), SIG_EOCD);
        assert_eq!(read_u32(&z64_out, e2_off.saturating_add(16)), u32::MAX);
        Ok(())
    }
}
