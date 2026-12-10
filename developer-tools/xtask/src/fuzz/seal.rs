//! A fuzz finding sealed for the one person who may read it (TASKS item 290; owner item 512; the
//! Chief Security Architect's ruling of 2026-12-07, FS1 to FS8).
//!
//! A finding of a public CI run leaves no copy of its input in any public place. Each input is
//! sealed to the recipient certificate committed at [`RECIPIENT`], whose private key the owner
//! alone holds, as CMS AuthEnvelopedData (RFC 5652, RFC 5083): the content under AES-256-GCM
//! (RFC 5084), its key carried by RSAES-OAEP with SHA-256 and MGF1-SHA-256 (RFC 8017; RFC 3560
//! for its use in CMS). OpenSSL's `cms` command makes it, an outside program as Cargo and QEMU
//! are (`host_tools` G1). Nothing falls back to the clear: a seal that fails, or whose file is not
//! that structure, is removed, and nothing is left to upload (FS4).
//!
//! The certificate is held to the fingerprint pinned here before anything is sealed, in the same
//! run (FS4). Until the owner's certificate is committed, nothing is pinned, and a finding is
//! reported by its kind and length alone and uploaded nowhere.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

/// The recipient certificate, from the repository's root: the public half of the owner's key.
pub(crate) const RECIPIENT: &str = "tests/fuzz/findings-recipient.pem";
/// The SHA-256 of [`RECIPIENT`]'s DER in lower-case hex, as `openssl x509 -noout -fingerprint
/// -sha256` prints it without the colons. `None` until the owner's certificate is committed
/// (owner item 512). A new certificate or fingerprint comes only on the Founder session's word,
/// and its merge request says so (FS2, S9).
pub(crate) const RECIPIENT_FINGERPRINT: Option<&str> = None;
/// The certificate's subject: this common name and nothing else (FS2).
const RECIPIENT_NAME: &str = "fuzz findings recipient";
/// The smallest RSA modulus taken for the recipient, in bits (S3).
const RECIPIENT_BITS: usize = 4096;

/// Where OpenSSL is looked for, in order; the first that reports OpenSSL 3 or later is used. On
/// the development Mac `/usr/bin/openssl` is LibreSSL, which can neither make nor read the sealed
/// files, and Homebrew's OpenSSL is in `/opt/homebrew/bin`, which a bare `PATH` leaves out (P2).
/// On CI's runner `openssl` is Ubuntu's (`docs/toolchain/VERIFICATION.md`).
const OPENSSL_PLACES: [&str; 4] = [
    "openssl",
    "/opt/homebrew/bin/openssl",
    "/usr/local/bin/openssl",
    "/usr/bin/openssl",
];

/// The seal, every parameter named (FS1). The input and the output go by path.
const SEAL: [&str; 6] = [
    "cms",
    "-encrypt",
    "-binary",
    "-outform",
    "DER",
    "-aes-256-gcm",
];
/// The key transport, given after the recipient, to which `-keyopt` applies (FS1).
const KEY_TRANSPORT: [&str; 6] = [
    "-keyopt",
    "rsa_padding_mode:oaep",
    "-keyopt",
    "rsa_oaep_md:sha256",
    "-keyopt",
    "rsa_mgf1_md:sha256",
];

/// The object identifiers the sealed file and the certificate are read for, as DER contents.
const AUTH_ENVELOPED_DATA: &[u8] = &[
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x17,
];
const DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
const RSAES_OAEP: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x07];
const MGF1: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x08];
const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
const AES256_GCM: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2e];
const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
/// basicConstraints (2.5.29.19).
const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];
/// keyUsage (2.5.29.15).
const KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x0f];
/// subjectKeyIdentifier (2.5.29.14) and authorityKeyIdentifier (2.5.29.35), which OpenSSL adds
/// by itself; the only extensions besides the two above that a recipient may carry.
const KEY_IDENTIFIERS: [&[u8]; 2] = [&[0x55, 0x1d, 0x0e], &[0x55, 0x1d, 0x23]];

/// An OpenSSL of version 3 or later, found by [`find_openssl`].
#[derive(Clone, Debug)]
pub(crate) struct OpenSsl {
    pub(crate) path: PathBuf,
    pub(crate) version: String,
}

/// The first of [`OPENSSL_PLACES`] that reports OpenSSL 3 or later. A missing one is an error,
/// never a reason to skip (FS8).
pub(crate) fn find_openssl() -> Result<OpenSsl> {
    let mut seen = Vec::new();
    for place in OPENSSL_PLACES {
        let Ok(out) = Command::new(place).arg("version").output() else {
            continue;
        };
        let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && openssl_3_or_later(&version) {
            return Ok(OpenSsl {
                path: PathBuf::from(place),
                version,
            });
        }
        seen.push(format!("{place} reports `{version}`"));
    }
    Err(format!(
        "fuzz: no OpenSSL 3 or later was found in {} ({}): it seals a finding's input (TASKS \
         item 290). LibreSSL cannot. On the Mac it is Homebrew's, in /opt/homebrew/bin",
        OPENSSL_PLACES.join(", "),
        if seen.is_empty() {
            "none of them runs".to_string()
        } else {
            seen.join("; ")
        }
    ))
}

/// Whether `version`, as `openssl version` prints it, is OpenSSL 3 or later.
pub(crate) fn openssl_3_or_later(version: &str) -> bool {
    version
        .strip_prefix("OpenSSL ")
        .and_then(|rest| rest.split('.').next())
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 3)
}

/// The recipient a run seals to: a copy written from the checked certificate's DER, which is
/// what OpenSSL reads, so the check and the seal read the same bytes (R1 (c)), and the
/// certificate's issuer and serial number, which every sealed file must name (R1 (b)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Recipient {
    pub(crate) path: PathBuf,
    id: RecipientId,
}

/// A certificate as CMS names its recipient: IssuerAndSerialNumber (RFC 5652 §10.2.4), each part
/// as the certificate's DER holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecipientId {
    issuer: Vec<u8>,
    serial: Vec<u8>,
}

/// Where a run writes the checked copy, under the target directory: never uploaded. A test writes
/// its own elsewhere (RR6).
pub(crate) const CHECKED_COPY: &str = "fuzz/checked-recipient.pem";

/// The recipient at `root`'s [`RECIPIENT`], held to `pin` ([`RECIPIENT_FINGERPRINT`] in a run),
/// its subject and its key's size before anything is built or sealed (FS4), and written out
/// again from its checked DER to `checked_copy`, which is the file OpenSSL is given (R1 (c),
/// FR1): `None` while neither the certificate nor a pin is committed, and an error if only one of
/// them is, or if they do not agree. It starts no program.
pub(crate) fn recipient_with(
    root: &Path,
    pin: Option<&str>,
    checked_copy: &Path,
) -> Result<Option<Recipient>> {
    let path = root.join(RECIPIENT);
    let pem = match fs::read_to_string(&path) {
        Ok(pem) => Some(pem),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("fuzz: {RECIPIENT}: {e}")),
    };
    match (pem, pin) {
        (None, None) => Ok(None),
        (Some(pem), Some(pin)) => {
            let (der, id) = checked_recipient(&pem, pin)?;
            let copy = checked_copy.to_path_buf();
            let written = copy
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&copy, pem_of(&der)));
            written.map_err(|e| format!("fuzz: {}: {e}", copy.display()))?;
            Ok(Some(Recipient { path: copy, id }))
        }
        (Some(_), None) => Err(format!(
            "fuzz: {RECIPIENT} is committed and no fingerprint is pinned for it in \
             fuzz/seal.rs: nothing is sealed to a certificate that is not pinned"
        )),
        (None, Some(_)) => Err(format!(
            "fuzz: a recipient fingerprint is pinned in fuzz/seal.rs and {RECIPIENT} is missing"
        )),
    }
}

/// `der` as PEM, in lines of 64 characters.
fn pem_of(der: &[u8]) -> String {
    let text = base64(der);
    let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
    for line in text.as_bytes().chunks(64) {
        pem.push_str(&String::from_utf8_lossy(line));
        pem.push('\n');
    }
    pem.push_str("-----END CERTIFICATE-----\n");
    pem
}

/// [`checked_recipient`] alone, for the tests.
#[cfg(test)]
pub(crate) fn check_recipient(pem: &str, pin: &str) -> Result {
    checked_recipient(pem, pin).map(drop)
}

/// The DER and the [`RecipientId`] of the certificate `pem`, which must be one certificate whose
/// SHA-256 is `pin`, whose subject is exactly `CN=`[`RECIPIENT_NAME`] and its issuer the same
/// (every sealed file names the issuer), whose key is RSA of at least [`RECIPIENT_BITS`] bits,
/// and which is an end entity whose key only enciphers keys: basicConstraints `CA:FALSE` and
/// keyUsage `keyEncipherment` alone, both critical, as the owner's command makes it (FZ2: the key
/// signs nothing but its own certificate), with no other extension but the key identifiers.
fn checked_recipient(pem: &str, pin: &str) -> Result<(Vec<u8>, RecipientId)> {
    let der = pem_certificate(pem)?;
    let fingerprint = crate::reproducible::hex(&intuence_crypto::Sha256::digest(&der), "");
    if fingerprint != pin {
        return Err(format!(
            "fuzz: {RECIPIENT}'s SHA-256 is {fingerprint}, not the {pin} pinned in fuzz/seal.rs: \
             nothing is sealed"
        ));
    }
    let certificate = read_certificate(&der)
        .ok_or_else(|| format!("fuzz: {RECIPIENT} is not a certificate this check can read"))?;
    let (subject, bits) = (&certificate.names, certificate.bits);
    if subject != &[RECIPIENT_NAME] {
        return Err(format!(
            "fuzz: {RECIPIENT}'s subject is {subject:?}, not one common name `{RECIPIENT_NAME}`"
        ));
    }
    if certificate.issuer != certificate.names {
        return Err(format!(
            "fuzz: {RECIPIENT}'s issuer is {:?}, not its own subject: every sealed file names \
             the issuer, so it is the recipient's own name alone",
            certificate.issuer
        ));
    }
    if bits < RECIPIENT_BITS {
        return Err(format!(
            "fuzz: {RECIPIENT}'s key is RSA of {bits} bits, under {RECIPIENT_BITS}"
        ));
    }
    if !certificate.only_enciphers_keys() {
        return Err(format!(
            "fuzz: {RECIPIENT} is not an end entity whose key only enciphers keys \
             (basicConstraints CA:FALSE and keyUsage keyEncipherment, both critical, and no other \
             extension but the key identifiers): nothing is sealed"
        ));
    }
    let id = certificate.id();
    Ok((der, id))
}

/// What [`checked_recipient`] reads of a certificate.
struct Certificate<'a> {
    /// The subject's common names; any other attribute is `?`.
    names: Vec<String>,
    /// The issuer's, read the same way.
    issuer: Vec<String>,
    /// The size of the RSA modulus, in bits.
    bits: usize,
    /// Each extension: its OID's bytes, whether it is critical, and its value's bytes.
    extensions: Vec<(&'a [u8], bool, &'a [u8])>,
    /// The issuer Name's contents and the serial number's, as the DER holds them.
    issuer_der: &'a [u8],
    serial: &'a [u8],
}

impl Certificate<'_> {
    /// How a sealed file names this certificate.
    fn id(&self) -> RecipientId {
        RecipientId {
            issuer: self.issuer_der.to_vec(),
            serial: self.serial.to_vec(),
        }
    }

    /// basicConstraints `CA:FALSE` (DER leaves the default out, so its value is an empty
    /// SEQUENCE) and keyUsage with `keyEncipherment` (bit 2) alone, both critical; each once;
    /// nothing else but the key identifiers.
    fn only_enciphers_keys(&self) -> bool {
        let once = |oid: &[u8]| {
            let mut found = self.extensions.iter().filter(|(id, _, _)| *id == oid);
            match (found.next(), found.next()) {
                (Some(&(_, critical, value)), None) => Some((critical, value)),
                _ => None,
            }
        };
        let end_entity = matches!(once(BASIC_CONSTRAINTS), Some((true, value))
            if matches!(elements(value).as_deref(), Some([(0x30, [])])));
        let enciphers = matches!(once(KEY_USAGE), Some((true, value))
            if matches!(elements(value).as_deref(), Some([(0x03, [0x05, 0x20])])));
        let known = self.extensions.iter().all(|&(id, critical, _)| {
            id == BASIC_CONSTRAINTS
                || id == KEY_USAGE
                || (KEY_IDENTIFIERS.contains(&id) && !critical && once(id).is_some())
        });
        end_entity && enciphers && known
    }
}

/// The DER of the one certificate in `pem`, which must be exactly one `CERTIFICATE` block and
/// whitespace (R1 (a)): anything before or after it, a key block or another certificate
/// included, refuses the run.
fn pem_certificate(pem: &str) -> Result<Vec<u8>> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let body = pem
        .trim()
        .strip_prefix(BEGIN)
        .and_then(|rest| rest.strip_suffix(END))
        .filter(|body| !body.contains("-----"))
        .ok_or_else(|| {
            format!(
                "fuzz: {RECIPIENT} is not exactly one PEM certificate and whitespace: nothing is \
                 sealed"
            )
        })?;
    let text: String = body.split_whitespace().collect();
    from_base64(&text).ok_or_else(|| format!("fuzz: {RECIPIENT}'s PEM is not Base64"))
}

/// A certificate's subject and issuer, the size of its RSA modulus, and its extensions (RFC 5280
/// §4.1, §4.2.1); `None` if it is not that shape.
fn read_certificate(der: &[u8]) -> Option<Certificate<'_>> {
    let [(0x30, certificate)] = elements(der)?[..] else {
        return None;
    };
    let (0x30, tbs) = *elements(certificate)?.first()? else {
        return None;
    };
    let fields = elements(tbs)?;
    // version [0], serial, signature, issuer, validity, subject, subjectPublicKeyInfo.
    let skip = usize::from(fields.first()?.0 == 0xa0);
    let (0x02, serial) = *fields.get(skip)? else {
        return None;
    };
    let (0x30, issuer) = *fields.get(skip + 2)? else {
        return None;
    };
    let (0x30, subject) = *fields.get(skip + 4)? else {
        return None;
    };
    let issuer_der = issuer;
    let (issuer, names) = (common_names(issuer)?, common_names(subject)?);
    let (0x30, key_info) = *fields.get(skip + 5)? else {
        return None;
    };
    let [(0x30, algorithm), (0x03, bits)] = elements(key_info)?[..] else {
        return None;
    };
    if elements(algorithm)?.first()? != &(0x06, RSA_ENCRYPTION) {
        return None;
    }
    let (&0, key) = bits.split_first()? else {
        return None;
    };
    // RSAPublicKey (RFC 8017 A.1.1): a SEQUENCE of the modulus and the exponent.
    let [(0x30, public_key)] = elements(key)?[..] else {
        return None;
    };
    let [(0x02, modulus), (0x02, _)] = elements(public_key)?[..] else {
        return None;
    };
    let modulus = match modulus {
        [0, rest @ ..] => rest,
        all => all,
    };
    let first = *modulus.first()?;
    let bits = modulus.len() * 8 - first.leading_zeros() as usize;
    // After the key: the unique identifiers [1] and [2], which are passed over, and the
    // extensions [3].
    let mut extensions = Vec::new();
    for &(tag, field) in &fields[skip + 6..] {
        match tag {
            0x81 | 0x82 => {}
            0xa3 => {
                let [(0x30, list)] = elements(field)?[..] else {
                    return None;
                };
                for (tag, extension) in elements(list)? {
                    if tag != 0x30 {
                        return None;
                    }
                    extensions.push(match elements(extension)?[..] {
                        [(0x06, oid), (0x04, value)] => (oid, false, value),
                        [(0x06, oid), (0x01, [0xff]), (0x04, value)] => (oid, true, value),
                        _ => return None,
                    });
                }
            }
            _ => return None,
        }
    }
    Some(Certificate {
        names,
        issuer,
        bits,
        extensions,
        issuer_der,
        serial,
    })
}

/// A Name's common names, in order; any other attribute is `?`.
fn common_names(name: &[u8]) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for (tag, set) in elements(name)? {
        if tag != 0x31 {
            return None;
        }
        for (tag, pair) in elements(set)? {
            let [(0x06, oid), (_, value)] = elements(pair)?[..] else {
                return None;
            };
            if tag != 0x30 {
                return None;
            }
            names.push(if oid == COMMON_NAME {
                String::from_utf8(value.to_vec()).ok()?
            } else {
                "?".to_string()
            });
        }
    }
    Some(names)
}

/// The folder beside a sealed file's own folder that OpenSSL writes into first: on the same file
/// system, and never uploaded (FR2).
pub(crate) const STAGING: &str = "sealing";

/// Seals `input` to `recipient` as `sealed` with `openssl`, OpenSSL's own words going to the
/// hidden log `hidden` (FS3). OpenSSL writes into [`STAGING`] beside `sealed`'s folder, and the
/// file is renamed to `sealed` only once [`check_sealed`] has passed it: the folder that is
/// uploaded never holds a file half written or unchecked, even if the job ends meanwhile (FR2).
/// On any failure neither file is left, so nothing is left to upload in the clear or otherwise
/// (FS4).
pub(crate) fn seal(
    openssl: &OpenSsl,
    recipient: &Recipient,
    input: &Path,
    sealed: &Path,
    hidden: &Path,
) -> Result {
    let staged = staged(sealed)?;
    let outcome = (|| {
        if let Some(dir) = staged.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("fuzz: {}: {e}", dir.display()))?;
        }
        let mut command = seal_command(openssl, &recipient.path, input, &staged);
        let status = super::hidden(&mut command, hidden)?
            .status()
            .map_err(|e| format!("fuzz: cannot start {}: {e}", openssl.path.display()))?;
        if !status.success() {
            return Err(format!(
                "fuzz: OpenSSL could not seal an input (exit {status}); its words are in the \
                 hidden log, and nothing is uploaded"
            ));
        }
        check_staged(&staged, &recipient.id)?;
        fs::rename(&staged, sealed).map_err(|e| format!("fuzz: {}: {e}", sealed.display()))
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&staged);
        let _ = fs::remove_file(sealed);
    }
    outcome
}

#[cfg(test)]
thread_local! {
    /// Each file [`check_staged`] read on this thread, for the test that holds FR2's order (RR5).
    pub(crate) static CHECKED: std::cell::RefCell<Vec<PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Reads `staged`, OpenSSL's output in [`STAGING`], and passes it to [`check_sealed`]: the file
/// is checked where OpenSSL wrote it, before it is renamed into the folder that is uploaded (FR2).
fn check_staged(staged: &Path, id: &RecipientId) -> Result {
    #[cfg(test)]
    CHECKED.with(|checked| checked.borrow_mut().push(staged.to_path_buf()));
    let bytes = fs::read(staged).map_err(|e| format!("fuzz: {}: {e}", staged.display()))?;
    check_sealed(&bytes, id)
}

/// Where OpenSSL writes `sealed` first: [`STAGING`] beside `sealed`'s folder, under the same
/// name, and never that folder itself.
pub(crate) fn staged(sealed: &Path) -> Result<PathBuf> {
    sealed
        .parent()
        .and_then(Path::parent)
        .zip(sealed.file_name())
        .map(|(above, name)| above.join(STAGING).join(name))
        .filter(|staged| staged.parent() != sealed.parent())
        .ok_or_else(|| {
            format!(
                "fuzz: {} has no folder beside its own to be sealed in",
                sealed.display()
            )
        })
}

/// The seal as OpenSSL takes it: [`SEAL`], then the recipient with [`KEY_TRANSPORT`] after it,
/// since each `-keyopt` applies to the `-recip` before it (OpenSSL 4.1.0 refuses them first with
/// "No key specified"), then the input and the output by path (FS1).
fn seal_command(openssl: &OpenSsl, recipient: &Path, input: &Path, sealed: &Path) -> Command {
    let mut command = Command::new(&openssl.path);
    command
        .args(SEAL)
        .arg("-recip")
        .arg(recipient)
        .args(KEY_TRANSPORT)
        .arg("-in")
        .arg(input)
        .arg("-out")
        .arg(sealed);
    command
}

/// Fails unless `der` is one CMS AuthEnvelopedData for one recipient, the certificate `id`
/// names (R1 (b)), its key carried by RSAES-OAEP with SHA-256 and MGF1-SHA-256 and its content
/// under AES-256-GCM with a tag (S6, FS1): what is uploaded is that, and nothing else.
pub(crate) fn check_sealed(der: &[u8], id: &RecipientId) -> Result {
    sealed_shape(der, id).ok_or_else(|| {
        "fuzz: a sealed file is not CMS AuthEnvelopedData for the pinned certificate with \
         RSAES-OAEP (SHA-256, MGF1-SHA-256) and AES-256-GCM: it is removed, and nothing is \
         uploaded"
            .to_string()
    })
}

fn sealed_shape(der: &[u8], id: &RecipientId) -> Option<()> {
    let [(0x30, info)] = elements(der)?[..] else {
        return None;
    };
    let [(0x06, kind), (0xa0, explicit)] = elements(info)?[..] else {
        return None;
    };
    let [(0x30, data)] = elements(explicit)?[..] else {
        return None;
    };
    if kind != AUTH_ENVELOPED_DATA {
        return None;
    }
    let fields = elements(data)?;
    // version, recipientInfos, authEncryptedContentInfo, [authAttrs], mac: no intuenceatorInfo.
    let [(0x02, _), (0x31, recipients), (0x30, content), rest @ ..] = &fields[..] else {
        return None;
    };
    let mac = match rest {
        [(0x04, mac)] | [(0xa1, _), (0x04, mac)] => mac,
        _ => return None,
    };
    if !(12..=16).contains(&mac.len()) {
        return None;
    }
    let [(0x30, transport)] = elements(recipients)?[..] else {
        return None;
    };
    // KeyTransRecipientInfo: version, rid, keyEncryptionAlgorithm, encryptedKey. The rid must
    // be IssuerAndSerialNumber naming the pinned certificate (RFC 5652 §6.2.1).
    let [(0x02, _), (0x30, rid), (0x30, algorithm), (0x04, _)] = elements(transport)?[..] else {
        return None;
    };
    let [(0x30, issuer), (0x02, serial)] = elements(rid)?[..] else {
        return None;
    };
    if issuer != id.issuer.as_slice() || serial != id.serial.as_slice() {
        return None;
    }
    let [(0x06, oaep), (0x30, parameters)] = elements(algorithm)?[..] else {
        return None;
    };
    if oaep != RSAES_OAEP {
        return None;
    }
    let mut hash = false;
    let mut mask = false;
    for (tag, field) in elements(parameters)? {
        match tag {
            0xa0 => hash = first_oid(field)? == SHA256,
            0xa1 => {
                let [(0x30, generator)] = elements(field)?[..] else {
                    return None;
                };
                let [(0x06, mgf), (0x30, inner)] = elements(generator)?[..] else {
                    return None;
                };
                mask = mgf == MGF1 && elements(inner)?.first()? == &(0x06, SHA256);
            }
            _ => {}
        }
    }
    let [(0x06, data_kind), (0x30, cipher), encrypted @ ..] = &elements(content)?[..] else {
        return None;
    };
    let encrypted_ok = matches!(encrypted, [] | [(0x80, _)]);
    (hash
        && mask
        && *data_kind == DATA
        && elements(cipher)?.first()? == &(0x06, AES256_GCM)
        && encrypted_ok)
        .then_some(())
}

/// A recipient for the certificate at `cert` as it is, unchecked, for the tests.
#[cfg(test)]
pub(crate) fn recipient_of(cert: &Path) -> Recipient {
    let der = pem_certificate(&fs::read_to_string(cert).unwrap()).unwrap();
    let id = read_certificate(&der).unwrap().id();
    Recipient {
        path: cert.to_path_buf(),
        id,
    }
}

/// The encrypted content's bytes in a sealed file, for the tests that change them.
#[cfg(test)]
fn encrypted_content(der: &[u8]) -> Option<&[u8]> {
    let [(0x30, info)] = elements(der)?[..] else {
        return None;
    };
    let [_, (0xa0, explicit)] = elements(info)?[..] else {
        return None;
    };
    let [(0x30, data)] = elements(explicit)?[..] else {
        return None;
    };
    let (0x30, content) = *elements(data)?.get(2)? else {
        return None;
    };
    match elements(content)?.get(2)? {
        (0x80, bytes) => Some(bytes),
        _ => None,
    }
}

/// The object identifier first in the algorithm identifier `field` holds.
fn first_oid(field: &[u8]) -> Option<&[u8]> {
    let [(0x30, identifier)] = elements(field)?[..] else {
        return None;
    };
    match elements(identifier)?.first()? {
        (0x06, oid) => Some(oid),
        _ => None,
    }
}

/// The DER elements of `bytes`, in order, as (tag, contents); `None` unless they fill it exactly.
/// A tag of more than one byte and BER's indefinite length are refused.
fn elements(mut bytes: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut all = Vec::new();
    while !bytes.is_empty() {
        let (&tag, rest) = bytes.split_first()?;
        if tag & 0x1f == 0x1f {
            return None;
        }
        let (&first, rest) = rest.split_first()?;
        let (len, rest) = if first < 0x80 {
            (usize::from(first), rest)
        } else {
            let n = usize::from(first & 0x7f);
            if n == 0 || n > 4 || rest.len() < n {
                return None;
            }
            let len = rest[..n]
                .iter()
                .fold(0usize, |len, &b| (len << 8) | usize::from(b));
            (len, &rest[n..])
        };
        if rest.len() < len {
            return None;
        }
        all.push((tag, &rest[..len]));
        bytes = &rest[len..];
    }
    Some(all)
}

/// The Base64 alphabet of RFC 4648 §4.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` in Base64 (RFC 4648 §4), padded.
pub(crate) fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(BASE64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of padded Base64 `text`; `None` if it is not that.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::new();
    for quad in text.chunks(4) {
        let pad = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut n = 0u32;
        for (i, &c) in quad.iter().enumerate() {
            let value = if i >= 4 - pad {
                0
            } else {
                BASE64.iter().position(|&a| a == c)? as u32
            };
            n |= value << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..4 - pad]);
    }
    Some(out)
}

#[cfg(test)]
pub(super) mod tests;
