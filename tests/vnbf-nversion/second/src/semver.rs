//! Semantic Versioning 2.0.0's grammar (semver.org, "Backus–Naur Form Grammar for Valid SemVer
//! Versions"), for a statement's `version` (signature encodings S3; reading A6).
//!
//! `<major>.<minor>.<patch>`, each a numeric identifier (`0`, or a non-zero digit followed by
//! digits); then optionally `-` and dot-separated pre-release identifiers, each non-empty, of
//! `[0-9A-Za-z-]`, and without a leading zero if all digits; then optionally `+` and
//! dot-separated build identifiers, each non-empty, of `[0-9A-Za-z-]`.

fn numeric(s: &str) -> bool {
    match s.as_bytes() {
        [] => false,
        [b'0'] => true,
        [b'0', ..] => false,
        bytes => bytes.iter().all(u8::is_ascii_digit),
    }
}

fn identifier_chars(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn pre_release(s: &str) -> bool {
    s.split('.').all(|id| {
        if !identifier_chars(id) {
            return false;
        }
        // All digits: a numeric identifier, so no leading zero.
        if id.bytes().all(|b| b.is_ascii_digit()) {
            numeric(id)
        } else {
            true
        }
    })
}

fn build(s: &str) -> bool {
    s.split('.').all(identifier_chars)
}

pub(crate) fn valid(v: &str) -> bool {
    let (rest, build_part) = match v.split_once('+') {
        Some((a, b)) => (a, Some(b)),
        None => (v, None),
    };
    let (core, pre_part) = match rest.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let mut parts = core.split('.');
    let three = [parts.next(), parts.next(), parts.next()];
    if parts.next().is_some() {
        return false;
    }
    let core_ok = three.iter().all(|p| p.is_some_and(numeric));
    core_ok && pre_part.is_none_or(pre_release) && build_part.is_none_or(build)
}
