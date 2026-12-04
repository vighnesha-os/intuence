//! The program images and manifests of ONBF errata EX3 to EX7 (TASKS item 241), from the second
//! side's writer: one input for each rule an EXE has that no other profile's inputs reach, with
//! the verdict it is for, so that a probe that stops reaching its rule fails a test
//! ([`tests::every_probe_has_its_verdict`]).

use onbf_second::build::{self, Part, cbor};
use onbf_second::container::{flag, kind, profile};
use onbf_second::sha2::sha256;

use crate::Input;
use crate::sweep::{pattern, schema, toolchain, words};

/// An input, and the second side's verdict on it: the stage's refusal line, or [`ACCEPTED`].
type Probe = (Input, &'static str);

const ACCEPTED: &str = "result accepted";
/// The refusals the probes are for, as `onbf-second` writes them.
const M: &str = "manifest refused # M";
const RESERVED: &str = "manifest refused # M-not-supported";
const KIND: &str = "structure refused # E1";
const KIND_RESERVED: &str = "structure refused # E1-not-supported";

/// The bare manifest the sweep flips bit by bit, and reads as every other profile's.
pub(crate) const MANIFEST: &str = "made/exe-manifest";

/// 2 GiB, the most `image_span` and `stack`'s `reserve` may be (errata EX3).
const MOST: u64 = 1 << 31;
/// Where [`sections`] end: the least `image_span` that holds them.
const END: u64 = 20_480;

/// A manifest's pairs, which a probe changes.
type Pairs = Vec<(u64, cbor::Enc)>;
type Edit = fn(&mut Pairs);

fn set(pairs: &mut Pairs, key: u64, value: cbor::Enc) {
    pairs.retain(|p| p.0 != key);
    pairs.push((key, value));
    pairs.sort_by_key(|p| p.0);
}

fn stack(reserve: u64, commit: u64) -> cbor::Enc {
    cbor::map(&[(0, cbor::uint(reserve)), (1, cbor::uint(commit))])
}

fn uints(of: &[u64]) -> cbor::Enc {
    cbor::array(&of.iter().map(|n| cbor::uint(*n)).collect::<Vec<_>>())
}

/// Keys 0 to 8, all that EX3 requires.
fn pairs(build_id: &[u8; 32], image_span: u64) -> Pairs {
    let cet = [(0, cbor::boolean(true)), (1, cbor::boolean(false))];
    vec![
        (0, cbor::uint(1)),
        (1, cbor::bytes(build_id)),
        (2, toolchain(4)),
        (3, cbor::uint(0)),
        (4, cbor::map(&cet)),
        (5, cbor::uint(16)),
        (6, uints(&[0, 3])),
        (7, cbor::uint(image_span)),
        (8, stack(1 << 20, 1 << 16)),
    ]
}

/// SEGMENTs of three permission sets and their relocations. The executable one's content ends
/// inside a page, and the last one has zero-filled pages.
fn sections() -> Vec<Part> {
    vec![
        Part::segment(flag::READ | flag::EXECUTE, pattern(6000, 10), 0, 8192),
        Part::segment(
            flag::READ | flag::WRITE | flag::RELRO,
            pattern(300, 11),
            8192,
            4096,
        ),
        Part::segment(flag::READ | flag::WRITE, pattern(50, 12), 12_288, 8192),
        Part::plain(kind::RELOCS, words(&[8192, 1 | 1 << 3, 12_288])),
    ]
}

/// An EXE image of `sections` after their manifest, whose build ID and span are theirs, changed by
/// `edit`.
fn image(mut sections: Vec<Part>, edit: Edit) -> Vec<u8> {
    let segments = || sections.iter().filter(|p| p.kind == kind::SEGMENT);
    let contents: Vec<&[u8]> = segments().map(|p| p.stored.as_slice()).collect();
    let end = segments().map(|p| p.mem_offset + p.mem_size).max();
    let mut manifest = pairs(&sha256(&contents), end.unwrap_or(4096));
    edit(&mut manifest);
    sections.insert(0, Part::plain(kind::MANIFEST, cbor::map(&manifest).0));
    build::image(profile::EXE, &sections, None)
}

/// [`sections`] and one more.
fn also(kind: u32) -> Vec<Part> {
    let mut s = sections();
    s.push(Part::plain(kind, pattern(40, 13)));
    s
}

/// The images.
fn images() -> Vec<(&'static str, Vec<Part>, Edit, &'static str)> {
    let rx = flag::READ | flag::EXECUTE;
    let rw = flag::READ | flag::WRITE;
    let as_made: Edit = |_| {};
    let mut no_relocs = sections();
    no_relocs.pop();
    // The packer pads the executable content to a whole page, so that no byte of the last page is
    // missing from the file. `exe`'s does not end on one, and both are valid.
    let mut whole_pages = sections();
    whole_pages[0] = Part::segment(rx, pattern(8192, 10), 0, 8192);
    // The last segment ends at 2 GiB, and a slot lies in it (errata A24 in every profile).
    let far = vec![
        Part::segment(rx, pattern(6000, 10), 0, 8192),
        Part::segment(rw, pattern(64, 12), MOST - 4096, 4096),
        Part::plain(kind::RELOCS, words(&[MOST - 4096, 1 | 1 << 7])),
    ];
    let one_page = vec![Part::segment(rx, pattern(100, 10), 0, 4096)];
    vec![
        ("exe", sections(), as_made, ACCEPTED),
        ("exe-no-relocs", no_relocs, as_made, ACCEPTED),
        ("exe-content-ends-a-page", whole_pages, as_made, ACCEPTED),
        ("exe-2-gib", far, as_made, ACCEPTED),
        ("exe-one-page", one_page, as_made, ACCEPTED),
        (
            "exe-span-above-the-end",
            sections(),
            |p| set(p, 7, cbor::uint(END + 4096)),
            ACCEPTED,
        ),
        (
            "exe-span-2-gib",
            sections(),
            |p| set(p, 7, cbor::uint(MOST)),
            ACCEPTED,
        ),
        (
            "exe-extension-key",
            sections(),
            |p| set(p, 1000, cbor::text("extension")),
            ACCEPTED,
        ),
        (
            "exe-entry-last-byte",
            sections(),
            |p| set(p, 5, cbor::uint(5999)),
            ACCEPTED,
        ),
        // X1, X2 and X4.
        (
            "ex5-exe-build-id-zero",
            sections(),
            |p| set(p, 1, cbor::bytes(&[0; 32])),
            "manifest refused # X1",
        ),
        (
            "exe-entry-in-zeroes",
            sections(),
            |p| set(p, 5, cbor::uint(6000)),
            "manifest refused # X2",
        ),
        (
            "exe-entry-in-data",
            sections(),
            |p| set(p, 5, cbor::uint(8192)),
            "manifest refused # X2",
        ),
        (
            "exe-segment-past-the-span",
            sections(),
            |p| set(p, 7, cbor::uint(END - 4096)),
            "manifest refused # X4",
        ),
        // The manifest every EXE had before EX3, and one with a key 1 beside it.
        ("exe-key-0-alone", sections(), |p| p.truncate(1), M),
        ("exe-keys-0-and-1", sections(), |p| p.truncate(2), M),
        // T2: an EXE has at least one SEGMENT.
        (
            "exe-no-segment",
            vec![],
            as_made,
            "structure refused # T2-count",
        ),
        // The kinds whose bytes are not defined, and EXPORTS, which is not an EXE's (A12).
        ("exe-strings", also(kind::STRINGS), as_made, KIND_RESERVED),
        (
            "exe-resources",
            also(kind::RESOURCES),
            as_made,
            KIND_RESERVED,
        ),
        ("exe-imports", also(kind::IMPORTS), as_made, KIND_RESERVED),
        ("exe-tls", also(kind::TLS), as_made, KIND_RESERVED),
        ("exe-unwind", also(kind::UNWIND), as_made, KIND_RESERVED),
        (
            "exe-debug-link",
            also(kind::DEBUG_LINK),
            as_made,
            KIND_RESERVED,
        ),
        ("exe-exports", also(kind::EXPORTS), as_made, KIND),
    ]
}

/// The bare manifests, each [`pairs`] with one change.
const MANIFESTS: &[(&str, Edit, &str)] = &[
    ("", |_| {}, ACCEPTED),
    // Each required key missing.
    ("-no-key-0", |p| p.retain(|k| k.0 != 0), M),
    ("-no-key-1", |p| p.retain(|k| k.0 != 1), M),
    ("-no-key-2", |p| p.retain(|k| k.0 != 2), M),
    ("-no-key-3", |p| p.retain(|k| k.0 != 3), M),
    ("-no-key-4", |p| p.retain(|k| k.0 != 4), M),
    ("-no-key-5", |p| p.retain(|k| k.0 != 5), M),
    ("-no-key-6", |p| p.retain(|k| k.0 != 6), M),
    ("-no-key-7", |p| p.retain(|k| k.0 != 7), M),
    ("-no-key-8", |p| p.retain(|k| k.0 != 8), M),
    // The reserved keys, unknown keys, another profile's keys, and an extension.
    ("-key-9", |p| set(p, 9, cbor::map(&[])), RESERVED),
    ("-key-10", |p| set(p, 10, cbor::array(&[])), RESERVED),
    ("-key-11", |p| set(p, 11, cbor::array(&[])), RESERVED),
    ("-key-12", |p| set(p, 12, cbor::uint(1)), M),
    ("-key-24", |p| set(p, 24, uints(&[0, 8])), M),
    ("-key-25", |p| set(p, 25, cbor::array(&[])), M),
    ("-key-999", |p| set(p, 999, cbor::uint(1)), M),
    ("-key-1000", |p| set(p, 1000, cbor::uint(1)), ACCEPTED),
    // Keys 0 to 5, checked as a kernel's are (EX7).
    ("-schema-2", |p| set(p, 0, cbor::uint(2)), M),
    ("-build-id-31", |p| set(p, 1, cbor::bytes(&[0; 31])), M),
    ("-build-id-text", |p| set(p, 1, cbor::text("id")), M),
    ("-toolchain-three-keys", |p| set(p, 2, toolchain(3)), M),
    (
        "-cpu-features-all",
        |p| set(p, 3, cbor::uint(0x3f)),
        ACCEPTED,
    ),
    ("-cpu-features-bit-6", |p| set(p, 3, cbor::uint(0x40)), M),
    (
        "-cet-one-key",
        |p| set(p, 4, cbor::map(&[(0, cbor::boolean(true))])),
        M,
    ),
    (
        "-cet-ibt",
        |p| {
            let both = [(0, cbor::boolean(true)), (1, cbor::boolean(true))];
            set(p, 4, cbor::map(&both));
        },
        M,
    ),
    ("-entry-text", |p| set(p, 5, cbor::text("16")), M),
    ("-entry-most", |p| set(p, 5, cbor::uint(u64::MAX)), ACCEPTED),
    // Key 6, `abi`.
    ("-abi-uint", |p| set(p, 6, cbor::uint(3)), M),
    ("-abi-no-part", |p| set(p, 6, uints(&[])), M),
    ("-abi-one-part", |p| set(p, 6, uints(&[0])), M),
    ("-abi-three-parts", |p| set(p, 6, uints(&[0, 3, 0])), M),
    (
        "-abi-text-part",
        |p| set(p, 6, cbor::array(&[cbor::uint(0), cbor::text("3")])),
        M,
    ),
    (
        "-abi-most",
        |p| set(p, 6, uints(&[65_535, 65_535])),
        ACCEPTED,
    ),
    ("-abi-major-65536", |p| set(p, 6, uints(&[65_536, 3])), M),
    ("-abi-minor-65536", |p| set(p, 6, uints(&[0, 65_536])), M),
    // Key 7, `image_span`.
    ("-span-text", |p| set(p, 7, cbor::text("4096")), M),
    ("-span-0", |p| set(p, 7, cbor::uint(0)), M),
    ("-span-4095", |p| set(p, 7, cbor::uint(4095)), M),
    ("-span-4096", |p| set(p, 7, cbor::uint(4096)), ACCEPTED),
    ("-span-4097", |p| set(p, 7, cbor::uint(4097)), M),
    ("-span-most", |p| set(p, 7, cbor::uint(MOST)), ACCEPTED),
    ("-span-past-most", |p| set(p, 7, cbor::uint(MOST + 4096)), M),
    (
        "-span-last-page",
        |p| set(p, 7, cbor::uint(u64::MAX - 4095)),
        M,
    ),
    // Key 8, `stack`.
    ("-stack-uint", |p| set(p, 8, cbor::uint(4096)), M),
    ("-stack-array", |p| set(p, 8, uints(&[4096, 4096])), M),
    ("-stack-empty", |p| set(p, 8, cbor::map(&[])), M),
    (
        "-stack-no-reserve",
        |p| set(p, 8, cbor::map(&[(1, cbor::uint(4096))])),
        M,
    ),
    (
        "-stack-no-commit",
        |p| set(p, 8, cbor::map(&[(0, cbor::uint(4096))])),
        M,
    ),
    ("-stack-least", |p| set(p, 8, stack(4096, 4096)), ACCEPTED),
    ("-stack-most", |p| set(p, 8, stack(MOST, MOST)), ACCEPTED),
    ("-stack-reserve-0", |p| set(p, 8, stack(0, 4096)), M),
    ("-stack-reserve-4097", |p| set(p, 8, stack(4097, 4096)), M),
    (
        "-stack-reserve-past-most",
        |p| set(p, 8, stack(MOST + 4096, 4096)),
        M,
    ),
    ("-stack-commit-0", |p| set(p, 8, stack(8192, 0)), M),
    ("-stack-commit-4097", |p| set(p, 8, stack(8192, 4097)), M),
    (
        "-stack-commit-past-reserve",
        |p| set(p, 8, stack(8192, 12_288)),
        M,
    ),
    (
        "-stack-commit-text",
        |p| {
            let both = [(0, cbor::uint(8192)), (1, cbor::text("4096"))];
            set(p, 8, cbor::map(&both));
        },
        M,
    ),
    // EX6: the registry's rules for nested maps hold for `stack`, and for the two before it.
    ("-stack-key-2", |p| nested(p, 8, stack_of(2)), M),
    ("-stack-key-999", |p| nested(p, 8, stack_of(999)), M),
    (
        "-stack-key-1000",
        |p| nested(p, 8, stack_of(1000)),
        ACCEPTED,
    ),
    ("-cet-key-2", |p| nested(p, 4, cet_of(2)), M),
    ("-cet-key-1000", |p| nested(p, 4, cet_of(1000)), ACCEPTED),
];

fn nested(pairs: &mut Pairs, key: u64, map: Pairs) {
    set(pairs, key, cbor::map(&map));
}

/// A `stack` with a third key.
fn stack_of(key: u64) -> Pairs {
    vec![
        (0, cbor::uint(8192)),
        (1, cbor::uint(4096)),
        (key, cbor::uint(1)),
    ]
}

/// A `cet` with a third key.
fn cet_of(key: u64) -> Pairs {
    vec![
        (0, cbor::boolean(true)),
        (1, cbor::boolean(false)),
        (key, cbor::uint(1)),
    ]
}

/// Every probe: the images, one of them nested too, and the bare manifests.
pub(crate) fn probes() -> Vec<Probe> {
    let probe = |name: String, mode: &str, bytes: Vec<u8>, verdict: &'static str| {
        let input = Input {
            name,
            source: "made",
            mode: mode.to_owned(),
            bytes,
        };
        (input, verdict)
    };
    let mut out = Vec::new();
    for (name, sections, edit, verdict) in images() {
        out.push(probe(
            format!("made/{name}"),
            "image",
            image(sections, edit),
            verdict,
        ));
    }
    // A package's payload may be an EXE.
    out.push(probe(
        "made/exe-nested".to_owned(),
        "nested",
        image(sections(), |_| {}),
        ACCEPTED,
    ));
    for (name, edit, verdict) in MANIFESTS {
        let mut p = pairs(&[0x5a; 32], END);
        edit(&mut p);
        out.push(probe(
            format!("{MANIFEST}{name}"),
            "manifest-1",
            cbor::map(&p).0,
            verdict,
        ));
    }
    // The manifest every EXE had before EX3.
    out.push(probe(
        format!("{MANIFEST}-key-0-alone"),
        "manifest-1",
        schema(&[]),
        M,
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_probe_has_its_verdict() {
        let probes = probes();
        for (input, expected) in &probes {
            let verdict = onbf_second::render(&input.bytes, &input.mode);
            let lines: Vec<&str> = verdict
                .lines()
                .filter(|l| l.contains(" refused # ") || l.starts_with("result "))
                .collect();
            let expected = if *expected == ACCEPTED {
                vec![ACCEPTED]
            } else {
                vec![*expected, "result refused"]
            };
            assert_eq!(lines, expected, "{}", input.name);
        }
        let mut names: Vec<&str> = probes.iter().map(|p| p.0.name.as_str()).collect();
        assert!(names.contains(&MANIFEST));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), probes.len(), "two probes have one name");
    }
}
