//! The `mldsa65` target (TASKS item 153): `intuence-crypto`'s ML-DSA-65 verifier (FIPS 204
//! Algorithm 3) under real test keys.
//!
//! **The keys.** The 13 ML-DSA-65 keys of `security/crypto/tests/vectors/mldsa-differential.txt`,
//! and its 52 ML-DSA-65 signatures by them, are read from that file as it is committed. The
//! project's own FIPS 204 implementation, `security/crypto/tools/mldsa_reference.py`, generated
//! each key from a seed ξ the file lists, and made each signature. The file's header says how
//! to regenerate it, and OpenSSL's ML-DSA agreed with it byte for byte. These are test keys:
//! their private halves are derived from public text.
//!
//! **The input:**
//! `key index (1 byte, mod 13) ‖ context length (1 byte) ‖ context ‖ signature (3,309 bytes) ‖
//! message (the rest)`. A shorter input is skipped. The seeds are the 52 committed signatures
//! in this layout ([`seed`]), so the fuzzer starts at the end of the verifier.
//!
//! **The oracle:**
//! - the verifier accepts an input exactly when its key, context, message and signature are one
//!   of the 52 committed vectors;
//! - an acceptance of anything else is a finding: a forgery, or a verifier that accepts too much;
//! - a committed vector refused is a finding too, and so is a panic in the verifier.
//!
//! Fuzzing finds bugs and proves nothing: a run that finds nothing says only that the inputs it
//! reached did not fail (requirements matrix row S73-12).

use std::sync::OnceLock;

use intuence_crypto::{
    MLDSA65_PUBLIC_KEY_BYTES, MLDSA65_SIGNATURE_BYTES, MlDsaError, mldsa65_verify,
};

/// The committed vectors, read where `intuence-crypto`'s tests read them.
const VECTORS: &str =
    include_str!("../../../../security/crypto/tests/vectors/mldsa-differential.txt");

/// ML-DSA-65's challenge seed c̃ is λ/4 = 48 bytes, the first part of a signature (FIPS 204
/// Algorithm 26); z and the hint follow it.
pub const CHALLENGE_BYTES: usize = 48;

/// The largest input a vector gives: the key index and the context's length, a 255-byte context,
/// the signature and a 4,096-byte message.
pub const LARGEST_SEED: usize = 2 + 255 + MLDSA65_SIGNATURE_BYTES + 4096;

/// One committed ML-DSA-65 signature: by which key, under which context, on which message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vector {
    pub key: usize,
    pub context: Vec<u8>,
    pub message: Vec<u8>,
    pub signature: [u8; MLDSA65_SIGNATURE_BYTES],
}

/// The committed ML-DSA-65 keys and signatures.
#[derive(Debug)]
pub struct Vectors {
    pub keys: Vec<[u8; MLDSA65_PUBLIC_KEY_BYTES]>,
    pub signatures: Vec<Vector>,
}

fn unhex(field: &str) -> Vec<u8> {
    if field == "-" {
        return Vec::new();
    }
    assert!(
        field.len().is_multiple_of(2),
        "an odd hex field in the vectors"
    );
    (0..field.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&field[i..i + 2], 16).expect("hex in the vectors"))
        .collect()
}

/// The vector file's ML-DSA-65 lines, read once:
/// - `key 65 <key> <xi> <public_key>`;
/// - `sig 65 <vector> <key> <rnd|-> <ctx|-> <message|-> <signature>`.
pub fn vectors() -> &'static Vectors {
    static VECTORS_65: OnceLock<Vectors> = OnceLock::new();
    VECTORS_65.get_or_init(|| {
        let mut keys = Vec::new();
        let mut signatures = Vec::new();
        for line in VECTORS.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.as_slice() {
                ["key", "65", index, _xi, public_key] => {
                    assert_eq!(
                        index.parse::<usize>().ok(),
                        Some(keys.len()),
                        "keys in order"
                    );
                    let key: [u8; MLDSA65_PUBLIC_KEY_BYTES] =
                        unhex(public_key).try_into().expect("a 1,952-byte key");
                    keys.push(key);
                }
                ["sig", "65", _vector, key, _rnd, context, message, signature] => {
                    signatures.push(Vector {
                        key: key.parse().expect("a key index"),
                        context: unhex(context),
                        message: unhex(message),
                        signature: unhex(signature).try_into().expect("a 3,309-byte signature"),
                    });
                }
                _ => {}
            }
        }
        assert_eq!(keys.len(), 13, "the vectors hold 13 ML-DSA-65 keys");
        assert_eq!(
            signatures.len(),
            52,
            "the vectors hold 52 ML-DSA-65 signatures"
        );
        assert!(signatures.iter().all(|v| v.key < keys.len()));
        Vectors { keys, signatures }
    })
}

/// The real ML-DSA-65 test key that the signature targets verify suite-1 entries against: key
/// 0 of the vectors.
pub fn suite1_key() -> &'static [u8; MLDSA65_PUBLIC_KEY_BYTES] {
    &vectors().keys[0]
}

/// One input, split by the layout above.
#[derive(Debug)]
pub struct Input<'a> {
    pub key: usize,
    pub context: &'a [u8],
    pub signature: &'a [u8; MLDSA65_SIGNATURE_BYTES],
    pub message: &'a [u8],
}

/// Splits `data` by the layout above, or `None` if it is too short to hold a signature.
pub fn split(data: &[u8]) -> Option<Input<'_>> {
    let (&key, rest) = data.split_first()?;
    let (&len, rest) = rest.split_first()?;
    let (context, rest) = rest.split_at_checked(usize::from(len))?;
    let (signature, message) = rest.split_at_checked(MLDSA65_SIGNATURE_BYTES)?;
    Some(Input {
        key: usize::from(key) % vectors().keys.len(),
        context,
        signature: signature.try_into().ok()?,
        message,
    })
}

/// `v` as a seed in the layout above.
pub fn seed(v: &Vector) -> Vec<u8> {
    let mut out = vec![
        u8::try_from(v.key).expect("13 keys"),
        u8::try_from(v.context.len()).expect("a context of at most 255 bytes"),
    ];
    out.extend_from_slice(&v.context);
    out.extend_from_slice(&v.signature);
    out.extend_from_slice(&v.message);
    out
}

fn same(v: &Vector, input: &Input<'_>) -> bool {
    v.key == input.key
        && v.context == input.context
        && v.message == input.message
        && v.signature == *input.signature
}

/// Verifies `data` and judges the verdict against `known` (the oracle above). Returns the
/// verdict, or `None` for an input too short to hold a signature.
pub fn judge(data: &[u8], known: &[Vector]) -> Option<Result<(), MlDsaError>> {
    let input = split(data)?;
    let key = &vectors().keys[input.key];
    let verdict = mldsa65_verify(key, input.message, input.context, input.signature);
    let committed = known.iter().any(|v| same(v, &input));
    match (verdict, committed) {
        (Ok(()), false) => panic!(
            "ML-DSA-65 accepted a signature that no committed vector holds (key {}): a forgery, \
             or a verifier that accepts too much",
            input.key
        ),
        (Err(e), true) => panic!(
            "ML-DSA-65 refused a committed vector (key {}): {e:?}",
            input.key
        ),
        _ => Some(verdict),
    }
}

/// The `mldsa65` target: [`judge`] against the 52 committed vectors. It returns the verdict, so
/// the tests and the control see what the target itself does.
pub fn exercise(data: &[u8]) -> Option<Result<(), MlDsaError>> {
    judge(data, &vectors().signatures)
}

/// The control `mldsa65_finds`: the target's own [`exercise`], with a plant that fails on the
/// first input that keeps a committed signature's c̃ under its key, changes its z or its hint,
/// and still reaches the verifier's last check, `ChallengeMismatch`. To get there an input must
/// keep the hint's encoding valid and every coefficient of z within its bound; one changed bit
/// of z usually does both, so the plant is found quickly. It shows the target reaches the last
/// check from its seeds, not that the fuzzer goes further. `cargo xtask fuzz` runs it before the
/// target, and replays what it finds on the target, which must pass it.
pub fn exercise_planted(data: &[u8]) {
    if exercise(data) != Some(Err(MlDsaError::ChallengeMismatch)) {
        return;
    }
    let Some(input) = split(data) else {
        return;
    };
    let reached = vectors().signatures.iter().any(|v| {
        v.key == input.key
            && v.signature[..CHALLENGE_BYTES] == input.signature[..CHALLENGE_BYTES]
            && v.signature[CHALLENGE_BYTES..] != input.signature[CHALLENGE_BYTES..]
    });
    assert!(
        !reached,
        "planted (mldsa65_finds): a changed z or hint reached ML-DSA-65's last check"
    );
}
