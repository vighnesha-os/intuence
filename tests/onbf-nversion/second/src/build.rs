//! A writer of ONBF images, from the same four documents as the parser: the unit tests' and the
//! comparator's way to make images of every profile, valid or with one rule broken, including
//! profiles no build makes yet (contract Q5). It is test equipment, and writes what it is told:
//! nothing here checks a rule.
//!
//! An image is laid out canonically (C1–C3). Each section with integrity 1 whose tree has hash
//! blocks gets a MERKLE section, appended after the given sections in their order. Every digest
//! and the content digest are computed (§4.3, §4.5, §4.6).

use crate::container::{ENTRY_SIZE, HEADER_SIZE, MAGIC, NO_MERKLE, PAGE, flag, kind};
use crate::merkle;
use crate::sha2::{sha256, sha512};

/// One section to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub kind: u32,
    pub flags: u32,
    /// The stored bytes: the content itself when `compression` is 0.
    pub stored: Vec<u8>,
    pub content_size: u64,
    pub mem_offset: u64,
    pub mem_size: u64,
    pub compression: u8,
    pub integrity: u8,
}

impl Part {
    /// A SEGMENT with permissions `perms` (READ, WRITE, EXECUTE, RELRO), integrity 1.
    pub fn segment(perms: u32, content: Vec<u8>, mem_offset: u64, mem_size: u64) -> Self {
        let content_size = content.len() as u64;
        Self {
            kind: kind::SEGMENT,
            flags: flag::REQUIRED | flag::MAPPABLE | perms,
            stored: content,
            content_size,
            mem_offset,
            mem_size,
            compression: 0,
            integrity: 1,
        }
    }

    /// Any other section, uncompressed, integrity 0.
    pub fn plain(kind: u32, content: Vec<u8>) -> Self {
        let content_size = content.len() as u64;
        Self {
            kind,
            flags: flag::REQUIRED,
            stored: content,
            content_size,
            mem_offset: 0,
            mem_size: content_size,
            compression: 0,
            integrity: 0,
        }
    }
}

/// Given the content digest, returns the signature block to append.
pub type Signer<'a> = &'a dyn Fn(&[u8; 64]) -> Vec<u8>;

/// An image of `profile` holding `parts`, then their MERKLE sections; signed by `sign`, which is
/// given the content digest and returns the signature block, or unsigned.
pub fn image(profile: u16, parts: &[Part], sign: Option<Signer<'_>>) -> Vec<u8> {
    // The sections in table order, each with its integrity value (digest, merkle_index).
    struct Row {
        part: Part,
        digest: [u8; 32],
        merkle_index: u32,
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut stores: Vec<Vec<u8>> = Vec::new();
    let count = parts.len();
    for part in parts {
        let (digest, merkle_index) = match part.integrity {
            0 => (sha256(&[&part.stored]), NO_MERKLE),
            1 => {
                let t = merkle::tree(&part.stored);
                if t.blocks == 0 {
                    (t.root, NO_MERKLE)
                } else {
                    let index = count.saturating_add(stores.len());
                    stores.push(t.store);
                    (t.root, u32::try_from(index).unwrap_or(NO_MERKLE))
                }
            }
            _ => ([0; 32], NO_MERKLE),
        };
        rows.push(Row {
            part: part.clone(),
            digest,
            merkle_index,
        });
    }
    for store in stores {
        let size = store.len() as u64;
        let part = Part {
            kind: kind::MERKLE,
            flags: flag::REQUIRED,
            stored: store,
            content_size: size,
            mem_offset: 0,
            mem_size: size,
            compression: 0,
            integrity: 2,
        };
        rows.push(Row {
            part,
            digest: [0; 32],
            merkle_index: NO_MERKLE,
        });
    }

    // Layout (C1, C2): the first section on a page after the table, each later one at its
    // alignment, zeros between.
    let n = rows.len() as u64;
    let table_end = HEADER_SIZE.saturating_add(ENTRY_SIZE.saturating_mul(n));
    let mut offsets = Vec::new();
    let mut cursor = table_end;
    for (i, row) in rows.iter().enumerate() {
        let align = if i == 0 || row.part.flags & flag::MAPPABLE != 0 {
            PAGE
        } else {
            8
        };
        let at = crate::bytes::align_up(cursor, align).unwrap_or(cursor);
        offsets.push(at);
        cursor = at.saturating_add(row.part.stored.len() as u64);
    }

    let mut file = vec![0u8; usize::try_from(cursor).unwrap_or(0)];
    put(&mut file, 0, &MAGIC);
    put(&mut file, 8, &1u16.to_le_bytes());
    put(&mut file, 12, &profile.to_le_bytes());
    put(&mut file, 14, &128u16.to_le_bytes());
    put(&mut file, 20, &u32::try_from(n).unwrap_or(0).to_le_bytes());
    put(&mut file, 24, &128u64.to_le_bytes());
    put(&mut file, 112, &1u16.to_le_bytes());
    for (i, (row, at)) in rows.iter().zip(&offsets).enumerate() {
        let e = usize::try_from(HEADER_SIZE.saturating_add(ENTRY_SIZE.saturating_mul(i as u64)))
            .unwrap_or(0);
        let p = &row.part;
        put(&mut file, e, &p.kind.to_le_bytes());
        put(&mut file, e.saturating_add(4), &p.flags.to_le_bytes());
        put(&mut file, e.saturating_add(8), &at.to_le_bytes());
        put(
            &mut file,
            e.saturating_add(16),
            &(p.stored.len() as u64).to_le_bytes(),
        );
        put(
            &mut file,
            e.saturating_add(24),
            &p.content_size.to_le_bytes(),
        );
        put(&mut file, e.saturating_add(32), &p.mem_offset.to_le_bytes());
        put(&mut file, e.saturating_add(40), &p.mem_size.to_le_bytes());
        put(
            &mut file,
            e.saturating_add(48),
            &[p.compression, p.integrity],
        );
        put(
            &mut file,
            e.saturating_add(52),
            &row.merkle_index.to_le_bytes(),
        );
        put(&mut file, e.saturating_add(64), &row.digest);
        put(&mut file, usize::try_from(*at).unwrap_or(0), &p.stored);
    }
    let digest = content_digest(&file);
    put(&mut file, 48, &digest);
    if let Some(sign) = sign {
        let block = sign(&digest);
        let at = crate::bytes::align_up(file.len() as u64, 8).unwrap_or(0);
        file.resize(usize::try_from(at).unwrap_or(0), 0);
        put(&mut file, 32, &at.to_le_bytes());
        put(&mut file, 40, &(block.len() as u64).to_le_bytes());
        file.extend_from_slice(&block);
    }
    file
}

/// §4.5 over `file`'s header and table, read raw: the section count is taken as it stands, and a
/// table that runs past the end is hashed as far as it goes.
pub fn content_digest(file: &[u8]) -> [u8; 64] {
    let count = file
        .get(20..24)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map_or(0, u32::from_le_bytes);
    let end =
        usize::try_from(HEADER_SIZE.saturating_add(ENTRY_SIZE.saturating_mul(u64::from(count))))
            .unwrap_or(usize::MAX)
            .min(file.len());
    let first = file.get(0..32).unwrap_or(&[]);
    let second = file.get(112..128).unwrap_or(&[]);
    let table = file.get(128..end).unwrap_or(&[]);
    sha512(&[first, second, table])
}

/// Writes `bytes` at `at`, as far as `file` reaches.
pub fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    let end = at.saturating_add(bytes.len()).min(file.len());
    if let Some(dst) = file.get_mut(at..end) {
        let n = dst.len();
        if let Some(src) = bytes.get(..n) {
            dst.copy_from_slice(src);
        }
    }
}

/// OCBOR-1 encoding (§5): shortest forms, maps given in the order they are written. It encodes
/// what it is told, so a test can write a non-canonical map on purpose.
pub mod cbor {
    /// One data item's encoding.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Enc(pub Vec<u8>);

    fn head(major: u8, value: u64) -> Vec<u8> {
        let m = major << 5;
        match value {
            0..=23 => vec![m | value as u8],
            24..=0xff => vec![m | 24, value as u8],
            0x100..=0xffff => {
                let mut v = vec![m | 25];
                v.extend_from_slice(&(value as u16).to_be_bytes());
                v
            }
            0x1_0000..=0xffff_ffff => {
                let mut v = vec![m | 26];
                v.extend_from_slice(&(value as u32).to_be_bytes());
                v
            }
            _ => {
                let mut v = vec![m | 27];
                v.extend_from_slice(&value.to_be_bytes());
                v
            }
        }
    }

    pub fn uint(v: u64) -> Enc {
        Enc(head(0, v))
    }

    pub fn bytes(b: &[u8]) -> Enc {
        let mut v = head(2, b.len() as u64);
        v.extend_from_slice(b);
        Enc(v)
    }

    pub fn text(s: &str) -> Enc {
        let mut v = head(3, s.len() as u64);
        v.extend_from_slice(s.as_bytes());
        Enc(v)
    }

    pub fn boolean(b: bool) -> Enc {
        Enc(vec![if b { 0xf5 } else { 0xf4 }])
    }

    pub fn array(items: &[Enc]) -> Enc {
        let mut v = head(4, items.len() as u64);
        for i in items {
            v.extend_from_slice(&i.0);
        }
        Enc(v)
    }

    pub fn map(pairs: &[(u64, Enc)]) -> Enc {
        let mut v = head(5, pairs.len() as u64);
        for (k, i) in pairs {
            v.extend_from_slice(&head(0, *k));
            v.extend_from_slice(&i.0);
        }
        Enc(v)
    }
}

/// One signature-block entry to write (§7.1; S1–S3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntrySpec {
    pub role: u64,
    pub suite: u64,
    pub key_id: [u8; 32],
    pub profile: u64,
    pub content_digest: [u8; 64],
    pub id: String,
    pub version: String,
    pub signing_time: u64,
    pub sig_ed25519: Vec<u8>,
    pub sig_mldsa: Vec<u8>,
}

impl EntrySpec {
    /// The entry map, with nothing missing and nothing extra.
    pub fn encode(&self) -> cbor::Enc {
        use cbor::*;
        let statement = map(&[
            (0, uint(1)),
            (1, uint(self.profile)),
            (2, bytes(&self.content_digest)),
            (3, text(&self.id)),
            (4, text(&self.version)),
            (5, uint(self.role)),
            (6, uint(self.signing_time)),
        ]);
        map(&[
            (1, uint(self.role)),
            (2, uint(self.suite)),
            (3, bytes(&self.key_id)),
            (4, array(&[])),
            (5, statement),
            (6, bytes(&self.sig_ed25519)),
            (7, bytes(&self.sig_mldsa)),
        ])
    }
}

/// A signature block holding `entries`, each an encoded entry map (§7.1).
pub fn sig_block(entries: &[cbor::Enc]) -> Vec<u8> {
    let mut b = b"ONBFSIG1".to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in entries {
        b.extend_from_slice(&(e.0.len() as u32).to_le_bytes());
        b.extend_from_slice(&e.0);
    }
    b
}
