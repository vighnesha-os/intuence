//! The Code Integrity Table: the images whose pages may ever be mapped executable, by the root of
//! each image's Merkle tree (ONBF §8.2; ADR-0002 Amendment 8, F3 to F5).
//!
//! The boot loader verifies a signature and describes the image in the boot info. This module makes
//! the table from that, once, at boot. Nothing adds to it afterwards, and no system call reaches it
//! (F5): [`Cit`] has one constructor, which takes the boot data, and no method that changes it.
//!
//! What the loader says of an image is trusted, and its shape is checked all the same: in
//! `origin_boot_info::check_cit_roots`, before anything the entry names is read, and here, where the
//! root is computed again from the page hashes. So a root the table holds is the root of the hashes
//! it holds, and pages are checked against those. An entry that fails either is refused, and so
//! is one whose memory the kernel has not kept; the boot goes on without it.

use core::fmt;

use origin_boot_info::{CitRoot, CitRootError};

#[cfg(target_os = "none")]
use core::fmt::Write;
#[cfg(target_os = "none")]
use origin_boot_info::{CitArrayError, MAX_CIT_ROOTS};
#[cfg(target_os = "none")]
use origin_frame::addr::PhysAddr;
#[cfg(target_os = "none")]
use origin_frame::early::{BootData, VerifiedImage};
#[cfg(target_os = "none")]
use origin_frame::once::SetOnce;

/// One image of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The root of the Merkle tree over the whole file.
    root: [u8; 32],
    /// The file's length in bytes.
    len: u64,
    /// The pages of the file that may be mapped executable: the first, and how many.
    execute: (u64, u64),
    /// The hash of each of the file's pages, whose root is `root`.
    page_hashes: &'static [[u8; 32]],
}

/// Why an image the loader verified is not in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The loader's entry has the wrong shape.
    Shape(CitRootError),
    /// The entry's root is not the root of its page hashes.
    Root,
    /// A page of the image or of its hashes is free, so anything may be in it.
    NotKept,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(error) => write!(f, "{error}"),
            Self::Root => f.write_str("its root is not that of its page hashes"),
            Self::NotKept => f.write_str("its memory was not kept"),
        }
    }
}

impl Listed {
    /// Takes `entry`, whose shape has been checked, if its root is the root of `page_hashes`.
    ///
    /// # Errors
    ///
    /// [`Refusal::Root`].
    pub fn check(entry: &CitRoot, page_hashes: &'static [[u8; 32]]) -> Result<Self, Refusal> {
        if onbf_merkle::root_of_leaves(entry.image_len, page_hashes) != Ok(entry.root) {
            return Err(Refusal::Root);
        }
        Ok(Self {
            root: entry.root,
            len: entry.image_len,
            execute: (entry.execute_offset / PAGE, entry.execute_len / PAGE),
            page_hashes,
        })
    }
}

const PAGE: u64 = onbf_merkle::BLOCK_SIZE as u64;

/// A listed image as the boot names it: the first eight bytes of its root, and what it is.
impl fmt::Display for Listed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("root ")?;
        for byte in self.root.iter().take(8) {
            write!(f, "{byte:02x}")?;
        }
        let (first, count) = self.execute;
        write!(
            f,
            ": a program of {} bytes, {} pages, {count} of them executable from page {first}",
            self.len,
            self.page_hashes.len()
        )
    }
}

/// The table.
#[cfg(target_os = "none")]
#[derive(Debug)]
pub struct Cit {
    /// What became of each of the loader's entries, in its order; or why there are none.
    images: Result<[Option<Result<Listed, Refusal>>; MAX_CIT_ROOTS], CitArrayError>,
}

#[cfg(target_os = "none")]
impl Cit {
    /// Makes the table from what the boot loader said. Called after the loader's memory was taken
    /// back: what the table names must not have gone with it.
    fn new(data: &BootData) -> Self {
        let images = data.verified_images().map(|images| {
            let mut slots = [None; MAX_CIT_ROOTS];
            for (slot, image) in slots.iter_mut().zip(images) {
                *slot = Some(image.map_err(Refusal::Shape).and_then(list));
            }
            slots
        });
        Self { images }
    }

    /// The images that may be mapped executable.
    pub fn images(&self) -> impl Iterator<Item = &Listed> {
        self.images
            .iter()
            .flatten()
            .filter_map(|slot| slot.as_ref()?.as_ref().ok())
    }
}

/// The entry of `image`, if its memory is the kernel's to keep and its root is right.
#[cfg(target_os = "none")]
fn list(image: VerifiedImage) -> Result<Listed, Refusal> {
    let kept = |(base, pages): (u64, u64)| {
        (0..pages).all(|i| !crate::memory::is_frame_free(PhysAddr::new(base + i * PAGE)))
    };
    if !image
        .entry
        .memory()
        .is_some_and(|m| m.into_iter().all(kept))
    {
        return Err(Refusal::NotKept);
    }
    Listed::check(image.entry, image.page_hashes)
}

/// Set once, by [`start`].
#[cfg(target_os = "none")]
static CIT: SetOnce<Cit> = SetOnce::new();

/// The table, once it has been made.
#[cfg(target_os = "none")]
pub fn table() -> Option<&'static Cit> {
    CIT.get()
}

/// Makes the table, once, and says what is in it, and what is not and why. The boot goes on either
/// way: nothing but a program's start needs the table (F3).
#[cfg(target_os = "none")]
pub fn start(com1: &mut dyn Write, data: &BootData) {
    let before = crate::time::monotonic_nanos();
    // A second call makes nothing: the table is the first one's.
    let _ = CIT.set(Cit::new(data));
    let took = crate::time::monotonic_nanos().saturating_sub(before) / 1000;
    let Some(cit) = table() else {
        return;
    };
    match &cit.images {
        Err(error) => {
            let _ = writeln!(
                com1,
                "origin-kernel: code integrity: the boot loader's list is refused: {error}"
            );
        }
        Ok(images) => {
            for (i, image) in images.iter().flatten().enumerate() {
                let _ = match image {
                    Ok(listed) => {
                        writeln!(com1, "origin-kernel: code integrity: image {i}: {listed}")
                    }
                    Err(why) => writeln!(
                        com1,
                        "origin-kernel: code integrity: image {i} is refused: {why}"
                    ),
                };
            }
        }
    }
    let _ = writeln!(
        com1,
        "origin-kernel: code integrity: {} in the table, in {took} us",
        cit.images().count()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry for `content`, with its page hashes.
    fn verified(content: &[u8]) -> (CitRoot, &'static [[u8; 32]]) {
        let hashes = std::vec![[0u8; 32]; content.len().div_ceil(4096)].leak();
        let root = onbf_merkle::root_and_leaves(content, hashes).unwrap();
        let entry = CitRoot {
            root,
            kind: 1,
            reserved: 0,
            image: 0x10_0000,
            image_len: content.len() as u64,
            page_hashes: 0x20_0000,
            page_hash_count: hashes.len() as u64,
            execute_offset: 0x2000,
            execute_len: 0x3000,
            reserved_tail: 0,
        };
        (entry, hashes)
    }

    #[test]
    fn an_image_is_listed_with_its_hashes() {
        let content: std::vec::Vec<u8> = (0..700_001u32).map(|i| (i % 251) as u8).collect();
        let (entry, hashes) = verified(&content);
        assert!(hashes.len() > 128, "the tree has two levels");
        let listed = Listed::check(&entry, hashes).unwrap();
        assert_eq!(listed.root, onbf_merkle::root(&content).unwrap());
        assert_eq!((listed.len, listed.execute), (700_001, (2, 3)));
        assert_eq!(listed.page_hashes, hashes);
        let said = std::format!("{listed}");
        let root: std::string::String = entry.root[..8]
            .iter()
            .map(|b| std::format!("{b:02x}"))
            .collect();
        assert_eq!(
            said,
            std::format!(
                "root {root}: a program of 700001 bytes, 171 pages, 3 of them executable from page 2"
            )
        );
    }

    /// A root that is not the hashes' own, a changed hash, one too few, and another length: each
    /// would leave a root in the table that no check of a page is against.
    #[test]
    fn a_root_that_is_not_its_hashes_is_refused() {
        let content = [0x5A; 3 * 4096 + 7];
        let (entry, hashes) = verified(&content);
        assert!(Listed::check(&entry, hashes).is_ok());

        let mut other = entry;
        other.root[31] ^= 1;
        assert_eq!(Listed::check(&other, hashes), Err(Refusal::Root));
        for at in 0..hashes.len() {
            let changed = hashes.to_vec().leak();
            changed[at][0] ^= 0x80;
            assert_eq!(Listed::check(&entry, changed), Err(Refusal::Root), "{at}");
        }
        assert_eq!(Listed::check(&entry, &hashes[1..]), Err(Refusal::Root));
        other = entry;
        other.image_len += 1;
        assert_eq!(Listed::check(&other, hashes), Err(Refusal::Root));
    }
}
