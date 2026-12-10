//! The seal's tests (TASKS item 290; FZ3 (b); FS5 (b), FS8). Every key here is a throwaway, made
//! by OpenSSL under `target/xtask/fuzz-seal-tests/` for these tests alone and left there until
//! the next run makes it again; none is the owner's. One 4096-bit key serves every certificate of
//! that size (R11). A missing OpenSSL fails them; none is skipped.

use std::path::PathBuf;
use std::process::Output;
use std::sync::OnceLock;

use super::*;
use crate::{repo_root, target_dir};

/// OpenSSL as the seal finds it.
fn openssl() -> OpenSsl {
    find_openssl().expect("OpenSSL 3 or later is needed by these tests (FS8): none was found")
}

fn run(args: &[&str]) -> Output {
    let out = Command::new(&openssl().path).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// The extensions the owner's command gives the certificate, as `req -addext` takes them.
const OWNERS_EXTENSIONS: [&str; 2] = [
    "basicConstraints=critical,CA:FALSE",
    "keyUsage=critical,keyEncipherment",
];

/// A throwaway key of `bits` and its self-signed certificate with `subject`, in `name`'s folder,
/// made with the owner's options (`t290-key-steps-as-given.md`: SHA-256, 1095 days, and
/// [`OWNERS_EXTENSIONS`]).
fn throwaway(name: &str, bits: u32, subject: &str) -> (PathBuf, PathBuf) {
    throwaway_with(name, bits, subject, &OWNERS_EXTENSIONS)
}

/// A fresh folder of the tests' own, `name`.
fn folder(name: &str) -> PathBuf {
    let dir = target_dir()
        .join("xtask")
        .join("fuzz-seal-tests")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A throwaway RSA key of `bits` at `key`.
fn make_key(key: &Path, bits: u32) {
    run(&[
        "genpkey",
        "-algorithm",
        "RSA",
        "-pkeyopt",
        &format!("rsa_keygen_bits:{bits}"),
        "-out",
        key.to_str().unwrap(),
    ]);
}

/// The one 4096-bit throwaway key of this test run, made once (R11).
fn shared_key() -> &'static PathBuf {
    static KEY: OnceLock<PathBuf> = OnceLock::new();
    KEY.get_or_init(|| {
        let key = folder("shared-key").join("throwaway-key.pem");
        make_key(&key, 4096);
        key
    })
}

/// [`throwaway`] with the `-addext` values `extensions` in place of the owner's. A certificate
/// of 4096 bits takes [`shared_key`]; any other size gets a key of its own.
fn throwaway_with(name: &str, bits: u32, subject: &str, extensions: &[&str]) -> (PathBuf, PathBuf) {
    let dir = folder(name);
    let key = if bits == 4096 {
        shared_key().clone()
    } else {
        let key = dir.join("throwaway-key.pem");
        make_key(&key, bits);
        key
    };
    let cert = dir.join("throwaway-cert.pem");
    let (k, c) = (key.to_str().unwrap(), cert.to_str().unwrap());
    let mut req = vec![
        "req", "-new", "-x509", "-key", k, "-sha256", "-days", "1095", "-subj", subject,
    ];
    for extension in extensions {
        req.extend(["-addext", *extension]);
    }
    req.extend(["-out", c]);
    run(&req);
    (key, cert)
}

/// The throwaway key and certificate the round trips use (P2), made as the owner's are, once.
pub(crate) fn pair() -> &'static (PathBuf, PathBuf) {
    static PAIR: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    PAIR.get_or_init(|| throwaway("pair", 4096, "/CN=fuzz findings recipient"))
}

/// The SHA-256 pin of the certificate in `pem`.
fn pin_of(pem: &str) -> String {
    crate::reproducible::hex(
        &intuence_crypto::Sha256::digest(&pem_certificate(pem).unwrap()),
        "",
    )
}

/// Opens `sealed` with the throwaway key, as the owner's steps do, or says why it would not.
pub(crate) fn open(
    sealed: &Path,
    key: &Path,
    cert: &Path,
    out: &Path,
) -> std::result::Result<Vec<u8>, String> {
    let _ = fs::remove_file(out);
    let done = Command::new(&openssl().path)
        .args(["cms", "-decrypt", "-binary", "-inform", "DER", "-in"])
        .arg(sealed)
        .arg("-inkey")
        .arg(key)
        .arg("-recip")
        .arg(cert)
        .arg("-out")
        .arg(out)
        .output()
        .unwrap();
    if done.status.success() {
        Ok(fs::read(out).unwrap())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

#[test]
fn openssl_is_found_and_only_3_or_later_is_taken() {
    let found = openssl();
    assert!(openssl_3_or_later(&found.version), "{found:?}");
    assert!(openssl_3_or_later(
        "OpenSSL 3.0.13 30 Jan 2024 (Library: OpenSSL 3.0.13 30 Jan 2024)"
    ));
    assert!(openssl_3_or_later(
        "OpenSSL 4.1.0 23 Oct 2026 (Library: OpenSSL 4.1.0 23 Oct 2026)"
    ));
    assert!(!openssl_3_or_later("LibreSSL 3.3.6"));
    assert!(!openssl_3_or_later("OpenSSL 1.1.1w  11 Sep 2023"));
    assert!(!openssl_3_or_later(""));
}

#[test]
fn a_sealed_input_opens_with_its_key_as_it_was_and_not_once_changed() {
    let (key, cert) = pair();
    let recipient = recipient_of(cert);
    let dir = cert.parent().unwrap().join("round-trips");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let hidden = dir.join("hidden.log");
    let every_byte: Vec<u8> = (0..=255).collect();
    let inputs: [(&str, &[u8]); 6] = [
        ("every-byte", &every_byte),
        ("cr", b"\r"),
        ("lf", b"\n"),
        ("crlf", b"\r\n"),
        ("empty", b""),
        ("control", b"CTRL\x00planted"),
    ];
    for (name, bytes) in inputs {
        let input = dir.join(format!("{name}.input"));
        let sealed = dir.join(format!("{name}.p7m"));
        fs::write(&input, bytes).unwrap();
        seal(&openssl(), &recipient, &input, &sealed, &hidden).unwrap();
        let der = fs::read(&sealed).unwrap();
        assert_eq!(check_sealed(&der, &recipient.id), Ok(()), "{name}");
        if bytes.len() >= 8 {
            assert!(
                !der.windows(bytes.len()).any(|w| w == bytes),
                "{name}: the sealed file holds the input in the clear"
            );
        }
        let out = dir.join(format!("{name}.out"));
        assert_eq!(
            open(&sealed, key, cert, &out).as_deref(),
            Ok(bytes),
            "{name}"
        );
        // One changed byte, in the encrypted content itself, short inputs too (R10), or in the
        // tag: GCM refuses it. Only the empty input has no content to change.
        let content = encrypted_content(&der).filter(|c| !c.is_empty());
        assert_eq!(content.is_none(), bytes.is_empty(), "{name}: its content");
        let content_at = content.map(|c| c.as_ptr().addr() - der.as_ptr().addr());
        for at in content_at.into_iter().chain([der.len() - 1]) {
            let mut changed = der.clone();
            changed[at] ^= 0x01;
            let bad = dir.join(format!("{name}-changed.p7m"));
            fs::write(&bad, &changed).unwrap();
            assert!(
                open(&bad, key, cert, &out).is_err(),
                "{name}: a sealed file with byte {at} changed was opened"
            );
        }
    }
    // OpenSSL's own words went to the hidden log, not to the test's output.
    assert!(hidden.is_file());
}

#[test]
fn a_seal_that_fails_leaves_nothing_to_upload() {
    let (_, cert) = pair();
    let dir = cert.parent().unwrap().join("failures");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let hidden = dir.join("hidden.log");
    let input = dir.join("secret.input");
    fs::write(&input, b"a secret input, never in the clear").unwrap();
    let sealed = dir.join("secret.p7m");
    // A stale file where the seal goes, and a recipient OpenSSL cannot read: the seal fails, and
    // the stale file is gone with it.
    fs::write(&sealed, b"a secret input, never in the clear").unwrap();
    let mut missing = recipient_of(cert);
    missing.path = dir.join("no-such-recipient.pem");
    assert!(seal(&openssl(), &missing, &input, &sealed, &hidden).is_err());
    assert!(!sealed.exists(), "a failed seal left a file to upload");
    assert!(
        !staged(&sealed).unwrap().exists(),
        "a failed seal left a file"
    );
    // The words OpenSSL said went to the hidden log.
    assert!(!fs::read(&hidden).unwrap().is_empty());
}

#[test]
fn only_the_ruled_structure_counts_as_sealed() {
    let (_, cert) = pair();
    let id = recipient_of(cert).id;
    let dir = cert.parent().unwrap().join("shapes");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("input");
    fs::write(&input, b"an input of some length").unwrap();
    let c = cert.to_str().unwrap();
    let i = input.to_str().unwrap();
    let made = |name: &str, args: &[&str]| {
        let out = dir.join(name);
        let mut all = vec!["cms", "-encrypt", "-binary", "-outform", "DER", "-in", i];
        all.extend_from_slice(args);
        all.extend_from_slice(&["-out", out.to_str().unwrap()]);
        run(&all);
        fs::read(out).unwrap()
    };
    let oaep = [
        "-keyopt",
        "rsa_padding_mode:oaep",
        "-keyopt",
        "rsa_oaep_md:sha256",
        "-keyopt",
        "rsa_mgf1_md:sha256",
    ];
    let mut ruled = vec!["-aes-256-gcm", "-recip", c];
    ruled.extend_from_slice(&oaep);
    assert_eq!(check_sealed(&made("ruled.p7m", &ruled), &id), Ok(()));
    // AES-256-CBC: EnvelopedData, not AuthEnvelopedData.
    let mut cbc = vec!["-aes-256-cbc", "-recip", c];
    cbc.extend_from_slice(&oaep);
    assert!(check_sealed(&made("cbc.p7m", &cbc), &id).is_err());
    // PKCS #1 v1.5 key transport, without OAEP.
    assert!(check_sealed(&made("pkcs1.p7m", &["-aes-256-gcm", "-recip", c]), &id).is_err());
    // OAEP with SHA-1, OpenSSL's default hash for it.
    assert!(
        check_sealed(
            &made(
                "oaep-sha1.p7m",
                &[
                    "-aes-256-gcm",
                    "-recip",
                    c,
                    "-keyopt",
                    "rsa_padding_mode:oaep"
                ]
            ),
            &id
        )
        .is_err()
    );
    // The input itself, and the ruled file cut short.
    assert!(check_sealed(b"an input of some length", &id).is_err());
    let whole = made("whole.p7m", &ruled);
    assert!(check_sealed(&whole[..whole.len() - 1], &id).is_err());
    assert!(check_sealed(&[], &id).is_err());
}

#[test]
fn the_recipient_is_held_to_its_pin_its_subject_and_its_size() {
    let (_, good) = throwaway("recipient", 4096, "/CN=fuzz findings recipient");
    let pem = fs::read_to_string(&good).unwrap();
    let pin = pin_of;
    assert_eq!(check_recipient(&pem, &pin(&pem)), Ok(()));
    // The pin agrees with OpenSSL's own fingerprint.
    let shown = run(&[
        "x509",
        "-in",
        good.to_str().unwrap(),
        "-noout",
        "-fingerprint",
        "-sha256",
    ]);
    let shown = String::from_utf8_lossy(&shown.stdout)
        .to_lowercase()
        .replace(':', "");
    assert!(shown.trim().ends_with(&pin(&pem)), "{shown}");
    // Another pin.
    assert!(check_recipient(&pem, &"0".repeat(64)).is_err());
    // Another field in the subject, and another common name.
    let (_, more) = throwaway("more", 4096, "/CN=fuzz findings recipient/O=Elsewhere");
    let more = fs::read_to_string(more).unwrap();
    assert!(
        check_recipient(&more, &pin(&more))
            .unwrap_err()
            .contains("subject")
    );
    let (_, other) = throwaway("other", 4096, "/CN=someone");
    let other = fs::read_to_string(other).unwrap();
    assert!(
        check_recipient(&other, &pin(&other))
            .unwrap_err()
            .contains("subject")
    );
    // Too small a key.
    let (_, small_cert) = throwaway("small", 2048, "/CN=fuzz findings recipient");
    let small_pem = fs::read_to_string(&small_cert).unwrap();
    assert!(
        check_recipient(&small_pem, &pin(&small_pem))
            .unwrap_err()
            .contains("2048 bits")
    );
    // Two certificates in one file.
    let two = format!("{pem}{pem}");
    assert!(check_recipient(&two, &pin(&pem)).is_err());
    // Not the owner's extensions: a CA, a key that may sign, either one not critical, either one
    // missing, one given twice, and an extension that is not a key identifier.
    for (name, extensions) in [
        (
            "ca",
            &["basicConstraints=critical,CA:TRUE", OWNERS_EXTENSIONS[1]][..],
        ),
        (
            "signs",
            &[
                OWNERS_EXTENSIONS[0],
                "keyUsage=critical,keyEncipherment,digitalSignature",
            ][..],
        ),
        (
            "bc-not-critical",
            &["basicConstraints=CA:FALSE", OWNERS_EXTENSIONS[1]][..],
        ),
        (
            "ku-not-critical",
            &[OWNERS_EXTENSIONS[0], "keyUsage=keyEncipherment"][..],
        ),
        ("no-ku", &[OWNERS_EXTENSIONS[0]][..]),
        ("no-bc", &[OWNERS_EXTENSIONS[1]][..]),
        (
            "eku",
            &[
                OWNERS_EXTENSIONS[0],
                OWNERS_EXTENSIONS[1],
                "extendedKeyUsage=emailProtection",
            ][..],
        ),
    ] {
        let (_, cert) = throwaway_with(name, 4096, "/CN=fuzz findings recipient", extensions);
        let cert = fs::read_to_string(cert).unwrap();
        assert!(
            check_recipient(&cert, &pin(&cert))
                .unwrap_err()
                .contains("only enciphers keys"),
            "{name}"
        );
    }
}

#[test]
fn the_seal_s_arguments_are_in_the_working_order() {
    let (input, sealed, cert) = (
        Path::new("in/x"),
        Path::new("out/x.p7m"),
        Path::new("c.pem"),
    );
    let command = seal_command(&openssl(), cert, input, sealed);
    let args: Vec<&std::ffi::OsStr> = command.get_args().collect();
    let mut expected: Vec<&std::ffi::OsStr> =
        SEAL.iter().copied().map(std::ffi::OsStr::new).collect();
    expected.extend(["-recip".as_ref(), cert.as_os_str()]);
    expected.extend(KEY_TRANSPORT.iter().copied().map(std::ffi::OsStr::new));
    expected.extend([
        "-in".as_ref(),
        input.as_os_str(),
        "-out".as_ref(),
        sealed.as_os_str(),
    ]);
    assert_eq!(args, expected);
    // FS1's parameters, every one named.
    assert_eq!(
        SEAL,
        [
            "cms",
            "-encrypt",
            "-binary",
            "-outform",
            "DER",
            "-aes-256-gcm"
        ]
    );
    assert_eq!(
        KEY_TRANSPORT,
        [
            "-keyopt",
            "rsa_padding_mode:oaep",
            "-keyopt",
            "rsa_oaep_md:sha256",
            "-keyopt",
            "rsa_mgf1_md:sha256"
        ]
    );
}

#[test]
fn a_recipient_issued_by_another_name_is_refused() {
    // A certificate like the owner's in all but its issuer: signed by another throwaway key.
    let (ca_key, ca_cert) = throwaway_with(
        "issuer",
        2048,
        "/CN=someone else",
        &[
            "basicConstraints=critical,CA:TRUE",
            "keyUsage=critical,keyCertSign",
        ],
    );
    let (key, _) = throwaway("issued", 4096, "/CN=fuzz findings recipient");
    let dir = key.parent().unwrap();
    let (csr, ext, cert) = (
        dir.join("issued.csr"),
        dir.join("ext.cnf"),
        dir.join("issued-cert.pem"),
    );
    fs::write(
        &ext,
        "[e]\nbasicConstraints = critical,CA:FALSE\nkeyUsage = critical,keyEncipherment\n",
    )
    .unwrap();
    let path = |p: &Path| p.to_str().unwrap().to_string();
    run(&[
        "req",
        "-new",
        "-key",
        &path(&key),
        "-subj",
        "/CN=fuzz findings recipient",
        "-out",
        &path(&csr),
    ]);
    run(&[
        "x509",
        "-req",
        "-in",
        &path(&csr),
        "-CA",
        &path(&ca_cert),
        "-CAkey",
        &path(&ca_key),
        "-set_serial",
        "2",
        "-days",
        "1",
        "-sha256",
        "-extfile",
        &path(&ext),
        "-extensions",
        "e",
        "-out",
        &path(&cert),
    ]);
    let pem = fs::read_to_string(&cert).unwrap();
    let pin = crate::reproducible::hex(
        &intuence_crypto::Sha256::digest(&pem_certificate(&pem).unwrap()),
        "",
    );
    let refused = check_recipient(&pem, &pin).unwrap_err();
    assert!(
        refused.contains("issuer") && refused.contains("someone else"),
        "{refused}"
    );
}

#[test]
fn a_recipient_past_its_end_date_still_seals_and_opens() {
    // The owner's certificate runs for 1095 days, and its end date is a reminder to review the
    // key, not a stop (`t290-key-steps-as-given.md`). This shows whether the OpenSSL that runs
    // the tests, the runner's in CI, still seals to a certificate whose dates have passed. Made
    // with `ca`, which takes dates in the past, and the owner's extensions.
    let dir = target_dir()
        .join("xtask")
        .join("fuzz-seal-tests")
        .join("expired");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.txt"), b"").unwrap();
    fs::write(dir.join("serial"), b"01\n").unwrap();
    let d = dir.to_str().unwrap();
    fs::write(
        dir.join("ca.cnf"),
        format!(
            "[ca]\ndefault_ca = throwaway\n[throwaway]\ndatabase = {d}/index.txt\n\
             new_certs_dir = {d}\nserial = {d}/serial\ndefault_md = sha256\npolicy = names\n\
             unique_subject = no\nx509_extensions = recipient\n[names]\ncommonName = supplied\n\
             [recipient]\nbasicConstraints = critical,CA:FALSE\n\
             keyUsage = critical,keyEncipherment\nsubjectKeyIdentifier = hash\n"
        ),
    )
    .unwrap();
    let (key, cert, csr) = (
        shared_key().clone(),
        dir.join("throwaway-cert.pem"),
        dir.join("throwaway.csr"),
    );
    let (k, c, r) = (
        key.to_str().unwrap(),
        cert.to_str().unwrap(),
        csr.to_str().unwrap(),
    );
    run(&[
        "req",
        "-new",
        "-key",
        k,
        "-subj",
        "/CN=fuzz findings recipient",
        "-out",
        r,
    ]);
    run(&[
        "ca",
        "-batch",
        "-config",
        &format!("{d}/ca.cnf"),
        "-selfsign",
        "-keyfile",
        k,
        "-in",
        r,
        "-startdate",
        "20200101000000Z",
        "-enddate",
        "20200102000000Z",
        "-notext",
        "-out",
        c,
    ]);
    let shown = run(&["x509", "-in", c, "-noout", "-enddate"]);
    assert!(
        String::from_utf8_lossy(&shown.stdout).contains("2020"),
        "the throwaway certificate was not made already expired"
    );
    // The recipient's own check takes it: the dates are not what it holds a recipient to.
    let pem = fs::read_to_string(&cert).unwrap();
    let pin = crate::reproducible::hex(
        &intuence_crypto::Sha256::digest(&pem_certificate(&pem).unwrap()),
        "",
    );
    assert_eq!(check_recipient(&pem, &pin), Ok(()));
    let input = dir.join("input");
    fs::write(&input, b"sealed after the end date").unwrap();
    let sealed = dir.join("input.p7m");
    let (hidden, out) = (dir.join("hidden.log"), dir.join("opened"));
    assert_eq!(
        seal(&openssl(), &recipient_of(&cert), &input, &sealed, &hidden),
        Ok(()),
        "{} would not seal to a certificate past its end date",
        openssl().version
    );
    assert_eq!(
        open(&sealed, &key, &cert, &out).as_deref(),
        Ok(&b"sealed after the end date"[..])
    );
}

#[test]
fn the_committed_recipient_and_its_pin_agree() {
    // Until the owner's certificate is committed, neither it nor a pin is (owner item 512).
    let copy = folder("committed").join("checked.pem");
    let committed = recipient_with(&repo_root(), RECIPIENT_FINGERPRINT, &copy);
    match RECIPIENT_FINGERPRINT {
        None => assert_eq!(committed, Ok(None)),
        Some(_) => assert!(matches!(committed, Ok(Some(_))), "{committed:?}"),
    }
    // A certificate without a pin is refused.
    if RECIPIENT_FINGERPRINT.is_none() {
        let root = target_dir()
            .join("xtask")
            .join("fuzz-seal-tests")
            .join("unpinned");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("tests/fuzz")).unwrap();
        let (_, cert) = pair();
        fs::copy(cert, root.join(RECIPIENT)).unwrap();
        assert!(
            recipient_with(&root, RECIPIENT_FINGERPRINT, &copy)
                .unwrap_err()
                .contains("no fingerprint is pinned")
        );
    }
}

#[test]
fn the_pem_is_one_certificate_and_whitespace_alone() {
    let (key, cert) = pair();
    let pem = fs::read_to_string(cert).unwrap();
    let key_pem = fs::read_to_string(key).unwrap();
    let (_, other) = throwaway("another", 2048, "/CN=fuzz findings recipient");
    let other = fs::read_to_string(other).unwrap();
    assert!(pem_certificate(&pem).is_ok());
    assert!(pem_certificate(&format!("\n  \r\n{pem}\n\n")).is_ok());
    // R1 (a): a block before the certificate, of a key or of another certificate, and any text
    // before or after it.
    for (case, text) in [
        ("a key block first", format!("{key_pem}{pem}")),
        ("another certificate first", format!("{other}{pem}")),
        ("another certificate after", format!("{pem}{other}")),
        ("text before", format!("Certificate:\n{pem}")),
        ("text after", format!("{pem}trailer\n")),
    ] {
        assert!(
            pem_certificate(&text)
                .unwrap_err()
                .contains("exactly one PEM certificate"),
            "{case}"
        );
        assert!(check_recipient(&text, &pin_of(&pem)).is_err(), "{case}");
    }
}

#[test]
fn a_seal_to_another_certificate_is_refused_and_removed() {
    // R1 (b): a file sealed to any key but the pinned certificate's is refused, and the seal
    // leaves nothing (R13).
    let (_, cert) = pair();
    let pinned = recipient_of(cert);
    let (_, second) = throwaway("second", 2048, "/CN=fuzz findings recipient");
    let second = recipient_of(&second);
    assert_ne!(pinned.id, second.id);
    let dir = folder("other-recipient");
    let (input, hidden) = (dir.join("input"), dir.join("hidden.log"));
    fs::write(&input, b"an input sealed to the wrong key").unwrap();
    let to_second = dir.join("to-second.p7m");
    seal(&openssl(), &second, &input, &to_second, &hidden).unwrap();
    let der = fs::read(&to_second).unwrap();
    assert_eq!(check_sealed(&der, &second.id), Ok(()));
    assert!(check_sealed(&der, &pinned.id).is_err());
    // OpenSSL handed the second certificate while the pinned one is checked for.
    let swapped = Recipient {
        path: second.path.clone(),
        id: pinned.id.clone(),
    };
    let sealed = dir.join("sealed").join("swapped.p7m");
    fs::create_dir_all(dir.join("sealed")).unwrap();
    assert!(
        seal(&openssl(), &swapped, &input, &sealed, &hidden)
            .unwrap_err()
            .contains("pinned certificate")
    );
    assert!(!sealed.exists(), "a refused seal left a file to upload");
    assert!(
        !staged(&sealed).unwrap().exists(),
        "a refused seal left a file"
    );
}

#[test]
fn the_checked_certificate_is_what_openssl_is_given() {
    // R1 (c): the run seals to a copy written from the DER that was checked.
    let (_, cert) = pair();
    let pem = fs::read_to_string(cert).unwrap();
    let root = folder("checked-copy");
    fs::create_dir_all(root.join("tests/fuzz")).unwrap();
    fs::write(root.join(RECIPIENT), format!("\n{pem}\n")).unwrap();
    let pin = pin_of(&pem);
    // RR6: the copy is written where the caller says, here under the test's own folder, and never
    // at the real run's `target/fuzz/checked-recipient.pem`.
    let real = target_dir().join(CHECKED_COPY);
    let before = fs::read(&real).ok();
    let copy = root.join("checked.pem");
    let recipient = recipient_with(&root, Some(&pin), &copy).unwrap().unwrap();
    assert_eq!(recipient.path, copy);
    assert_eq!(
        fs::read(&real).ok(),
        before,
        "the run's own checked copy was written"
    );
    // FR1: the file OpenSSL is given is the checked DER written out again, which hashes to the
    // pin; not the committed file, whose whitespace differs.
    let written = fs::read_to_string(&recipient.path).unwrap();
    let der = pem_certificate(&written).unwrap();
    assert_eq!(
        crate::reproducible::hex(&intuence_crypto::Sha256::digest(&der), ""),
        pin
    );
    assert_eq!(written, pem_of(&der));
    assert_ne!(written, fs::read_to_string(root.join(RECIPIENT)).unwrap());
    assert_eq!(recipient.id, recipient_of(cert).id);
    // Another pin, or a key block before the certificate, is refused before anything is written.
    let _ = fs::remove_file(&recipient.path);
    assert!(recipient_with(&root, Some(&"0".repeat(64)), &copy).is_err());
    let key_pem = fs::read_to_string(shared_key()).unwrap();
    fs::write(root.join(RECIPIENT), format!("{key_pem}{pem}")).unwrap();
    assert!(recipient_with(&root, Some(&pin_of(&pem)), &copy).is_err());
    assert!(!recipient.path.exists());
}

#[test]
fn openssl_writes_beside_the_uploaded_folder_and_the_file_moves_in_once_checked() {
    // FR2: what OpenSSL writes is never in the folder that is uploaded until `check_sealed` has
    // passed it. OpenSSL runs behind a script that notes its arguments and what that folder holds
    // as OpenSSL starts.
    let (key, cert) = pair();
    let recipient = recipient_of(cert);
    let dir = folder("staging");
    let uploaded = dir.join("sealed");
    fs::create_dir_all(&uploaded).unwrap();
    let (input, hidden) = (dir.join("input"), dir.join("hidden.log"));
    let bytes = b"an input sealed beside the uploaded folder";
    fs::write(&input, bytes).unwrap();
    let (noted, listed) = (dir.join("arguments"), dir.join("listing"));
    let real = openssl();
    let script = dir.join("openssl");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nls -A '{}' > '{}'\nexec '{}' \"$@\"\n",
            noted.display(),
            uploaded.display(),
            listed.display(),
            real.path.display()
        ),
    )
    .unwrap();
    let mut permissions = fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    fs::set_permissions(&script, permissions).unwrap();
    let noting = OpenSsl {
        path: script,
        version: real.version,
    };
    let sealed = uploaded.join("x.p7m");
    CHECKED.with(|checked| checked.borrow_mut().clear());
    seal(&noting, &recipient, &input, &sealed, &hidden).unwrap();
    // RR5: the one file `check_staged` read is OpenSSL's output in the staging folder, so the
    // check came before the rename into the uploaded folder, and not after it.
    assert_eq!(
        CHECKED.with(|checked| checked.take()),
        [dir.join(STAGING).join("x.p7m")]
    );
    let noted = fs::read_to_string(&noted).unwrap();
    let out = noted
        .lines()
        .skip_while(|a| *a != "-out")
        .nth(1)
        .map(PathBuf::from);
    assert_eq!(out, Some(dir.join(STAGING).join("x.p7m")), "{noted}");
    assert_eq!(
        fs::read_to_string(&listed).unwrap(),
        "",
        "the uploaded folder held a file while OpenSSL ran"
    );
    assert!(!dir.join(STAGING).join("x.p7m").exists());
    assert_eq!(
        open(&sealed, key, cert, &dir.join("opened")).as_deref(),
        Ok(&bytes[..])
    );
}

#[test]
fn base64_is_rfc_4648_s() {
    // RFC 4648 §10.
    for (plain, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64(plain.as_bytes()), coded);
        assert_eq!(from_base64(coded).as_deref(), Some(plain.as_bytes()));
    }
    let every: Vec<u8> = (0..=255).collect();
    assert_eq!(from_base64(&base64(&every)), Some(every));
    assert_eq!(from_base64("Zg="), None);
    assert_eq!(from_base64("Z!=="), None);
    assert_eq!(from_base64("Z==="), None);
}
