# ADR-0001: Verified Native Binary Format (VNBF)

| | |
|---|---|
| Status | **Accepted** by the owner, 2026-11-07. Amendment 1 (a set of names, and a file whose name and contents disagree) accepted on 2026-12-03 by the Founder session under item 440, as item 463: its names were never built, and Amendment 2 replaces them. Its rules for a file whose extension and contents disagree (N4 to N7) stand. Amendment 2 (the formats' brand-free names) accepted on 2026-12-10 by the owner, as item 535: applied by the rename |
| Covers these CLAUDE.md §18 topics | application executable format; package format; cryptographic profile; driver packaging and trust (the runtime Driver ABI gets its own ADR) |
| Specification | `docs/spec/VNBF.md` v1.0 (design) |
| Evidence | `docs/research/2026-11-07-vnbf.md` (R1–R20, E1–E4) |

## Context

CLAUDE.md v7.0 named four native formats (`.program`, `.installer`, `.sealedapp`, `.drvpkg`). It left three formats undefined: shared libraries, the kernel image and the release manifest. It also said `.program` would carry an ELF64 PIE payload "initially".

Intuence Operating System uses a framekernel. Its memory-safety argument depends on every non-TCB service being *compiled* as safe Rust against the privileged framework (R1).

Executable and package formats are long-lived ABI commitments. Every binary a third party ships must stay loadable. So these decisions were made before any loader code exists.

## Decision 1: one container, native segments

**Decision.** All native artifacts are profiles of one container, VNBF: EXE, LIB, APP, PKG, DRV, KRN, SYS and SYM. Executables use VNBF's own segment table. ELF64 PIE exists only as `rust-lld` output on the build host, and `vnbf-pack` converts it under strict rules (spec §6.1.2).

**Alternatives.**
- (b) ELF64 inside the container, as §43 said.
- (c) ELF now, native later.

**Evidence.**
- ELF allows segments that share file pages, text relocations, interpreters and many dynamic tags. A privileged loader would have to parse and police all of them.
- Content-addressed, Merkle-verified package stores show the value of page-aligned, verifiable layouts (R10, R11).

**Trade-offs.**
- Gains:
  - a small, strict parser in the privileged loader
  - W^X, page separation and "no text relocations" hold by construction
- Costs:
  - a host converter
  - a detached symbol file (`.syms`) for debugging

**Migration consequences.** None now, because nothing has shipped. Option (c) would have meant two loaders and permanent support for ELF-payload binaries.

## Decision 2: third-party drivers are user-mode only

**Decision.**
- Vendor drivers run as separate processes, confined by the IOMMU, with device-bound capabilities. They are restarted on failure.
- Kernel-mode drivers are first-party only, built from Intuence Operating System source inside the measured kernel image of the unified release.

**Alternatives.**
- (b) Intuence Operating System builds vendor kernel source. This conflicts with CLAUDE.md §3 and §5, which forbid third-party driver code in the runtime.
- (c) Binary kernel drivers with the system's signature, as Windows does.

**Evidence.**
- A binary loaded into ring 0 cannot show that it was compiled as safe Rust, so it voids the framekernel's TCB argument (R1).
- Windows moved the same way in 2026. Microsoft's Driver Quality Initiative describes "the third-party kernel mode driver transition" to user-mode drivers or Microsoft's own class drivers. Microsoft is also removing trust for cross-signed kernel drivers from April 2026 (R18).

**Trade-offs.**
- Third-party drivers pay for interrupt delivery and IPC. That overhead is to be measured.
- Vendors must target the system's user-mode Driver ABI.
- Devices that need a high-performance user-mode model, such as GPUs, need careful driver-ABI design.

**Migration consequences.** Loosening this later would need a new ADR and would weaken the TCB argument. Starting strict is the reversible direction.

## Decision 3: hybrid signatures

**Decision.**
- Every VNBF signature carries Ed25519 (RFC 8032) and ML-DSA-65 (FIPS 204), and both must verify.
- Root, kernel and release keys use Ed25519 with ML-DSA-87.
- Hashes: SHA-512 for content digests, SHA-256 for Merkle trees.
- Intuence Operating System contains verification code only.

**Alternatives.**
- (b) ML-DSA-87 alone.
- (c) Ed25519 alone, with post-quantum later.
- (d) Hybrid plus hash-based (LMS or SLH-DSA) root keys.

**Evidence.**
- FIPS 204 and 205 are final, and FIPS 204 has a NIST errata sheet (R7, R8).
- CNSA 2.0 allows ML-DSA-87 for software signing and prefers LMS/XMSS (R9).
- BoringSSL advises ML-DSA-65 unless CNSA 2.0 compliance is the goal (R7).
- Signature size is about 3.4 KB, which is negligible for packages.

**Trade-offs.**
- Two verifiers to implement originally and test: SHA-512, SHAKE, Curve25519 and the ML-DSA NTT.
- Signatures are larger than classical ones.
- In return, a forgery must break both algorithms. That protects against a future quantum computer and against a flaw in a young algorithm or a young implementation.

**Migration consequences.** Suite IDs and the reserved 32-byte digest slot let a new suite (for example hash-based roots) be added without a new format major version. Old suites can be retired by signed policy.

**Note (2026-12-03; item 452, accepted by the Founder session under item 440).** The role `system-boot-program`, added by VNBF errata EX2 for the first signed program, uses Ed25519 with ML-DSA-87 too (errata EX4). It is in neither list above, because it did not exist then. It goes with root, kernel and release keys: its key is one of the system's own, and the boot loader trusts it as it trusts the kernel's.

## Decision 4: open publishing, in tiers

**Decision.** Three tiers: Verified (free registration with identity checks), Notarized (Verified plus a notary counter-signature) and Unverified (self-generated key).
- Unverified apps install only after explicit consent.
- They are per-user and always sandboxed.
- Their signing key is pinned at first install.
- Drivers are never accepted from the Unverified tier and always need the project's attestation (spec §7.7).

**Alternatives.**
- (b) Signed by the project only.
- (c) Fully open with warnings only.

**Evidence.** On Windows, signing certificates cost money and no OV or EV certificate bypasses SmartScreen reputation (R17). Free, identity-based registration removes that barrier without giving up accountability.

**Trade-offs.** Intuence Operating System must run a Publisher CA, identity verification and a notary service. The Unverified tier is attack surface, bounded by consent and the sandbox.

**Migration consequences.** Tier policy is signed data. It can tighten or relax without a format change.

## Decision 5: 64-bit only, no Windows formats

**Decision** (owner's own wording: "No Windows .exe or .msi file support, no 32 bit support, only 64 bit"):
- the header `arch` accepts only x86-64 (LP64)
- there is no IA-32, no x32 and no 16-bit code
- there is no foreign-format handler entry point
- the Framekernel has no 32-bit compatibility mode and no 32-bit system-call entry
- `vnbf-pack` rejects 32-bit and x32 objects

**Alternatives.**
- (a) Native-only, with a reserved slot for a sandboxed compatibility runtime.
- (c) Windows compatibility in version 1.

**Trade-offs.** There is no access to the Windows application catalogue, so the system's value rests entirely on native apps. In return there is no Win32 reimplementation, no 32-bit legacy paths in kernel entry and context switching, and less attack surface.

**Migration consequences.** Adding Windows compatibility later would need a new ADR and a new manifest entry-point type, which is a non-breaking extension. There is no plan for 32-bit support at any point.

## Approved defaults

The owner accepted all twelve defaults in spec Appendix B:
1. the umbrella format with the `.shlib` extension
2. KRN and SYS profiles
3. VCBOR-1 manifests compiled from TOML
4. no X.509 in the package path
5. Merkle-SHA256-4K hashing
6. zstd for transport, with uncompressed installs
7. an `x86-64-v3` baseline, shadow stack on by default, IBT later
8. frame pointers, with `panic=abort` until Intuence Operating System `std` exists
9. eager binding and full RELRO, with no static constructors
10. private system calls, with `system.core` as the only stable ABI
11. no downgrade except to the version kept locally
12. "Try" without installing

## Still open (owned elsewhere)

- **Boot trust anchor**: signing under Microsoft UEFI CA 2023, or Intuence Operating System keys enrolled in firmware. Owned by the M1 boot ADR (R5).
- **Integer key numbers** for the VCBOR-1 schemas: assigned when `vnbf-format` is implemented. *Resolved for the policy and the KRN profile on 2026-11-07 (owner decisions K1–K4): `docs/spec/VNBF-manifest-keys.md`. The other profiles follow the same registry.*
- **User-process ABI details** (TLS model, calling-convention specifics, system-call mechanism): owned by the user-ABI ADR, M4–M6.
- **Vector icon format**: owned by the UI ADR.

## Amendment 1 (Accepted, 2026-12-03, by the Founder session under item 440, as item 463): Arnava's names, and a file whose name and contents disagree

**Status: Accepted as text. Nothing of it is built, and nothing in the tree is renamed now.** It carries out items 461 (the owner's) and 462 (the Founder session's, under item 440). N1 and N2 are applied by the rename (item 432). N4 to N6 are built with the services that open, start and install files (M6 and M7), and N7 with the desktop's file views (M8). `CLAUDE.md`, `docs/spec/ONBF.md` and the code keep today's names until the rename runs.

### N1. The container's name and the extensions

The container becomes ANBF, Arnava Native Binary Format. Profile numbers and contents stay as they are.

| ID | Profile | Extension today | With the rename |
|---|---|---|---|
| 1 | EXE | `.ose` | `.aexe` |
| 2 | LIB | `.osl` | `.alib` |
| 3 | APP | `.oapp` | `.aapp` |
| 4 | PKG | `.osi` | `.ainst` |
| 5 | DRV | `.od` | `.adrv` |
| 6, 7 | KRN, SYS | `.onbf` | `.anbf` |
| 8 | SYM | `.osym` | `.asym` |

Interface sources change from `.oidl` to `.anidl`. They are text, not a profile of the container.

### N2. The bytes that carry the old letters follow in the same run

- The header's magic becomes `89 41 4E 42 46 0D 0A 1A`. The magics `ONBFSIG1`, `ONBFKEY1` and `ONBFTKEY` become `ANBFSIG1`, `ANBFKEY1` and `ANBFTKEY`. Every length stays, so no offset moves.
- `format_major` stays 1, because nothing has shipped. A file with the old magic is refused as any other wrong magic is. No reader accepts both (ONBF-R6).
- The header's magic is inside the content digest (§4.5), and the Merkle root's label `ONBF-MERKLE-1` is inside every root (§4.6). So every root, digest, signature, signed vector and stored fixture is made again. The rename's contract lists them, and it decides the strings that carry the product's name, such as the signature's context `origin/onbf/1/<role>`.

### N3. How a new native file type gets its extension

It needs a written specification and a decision of its own. Its extension is "a" and then a clear English word or abbreviation, at least four characters in all, in lower case, checked against the public lists on the day. None is reserved in advance.

### N4. A file whose name and contents disagree is refused

What may run is decided by the signed contents, as before. The name is checked as well, so that a file cannot look like one thing and be another.

- **When:** a person or a program names a file and asks for what its type does: open it, start it, try it or install it, or add it as a driver.
- **Refused, in both directions:**
  - the name has one of N1's seven extensions, and the contents are not the container, or are a profile that the extension does not stand for. `.anbf` stands for KRN and SYS, and each other extension for one profile;
  - the contents are the container, and the name does not have that profile's extension. A picture's name, the interface sources' `.anidl` and a name with no extension are all refused here.
- **How a name is read:** the extension is what follows the last dot. A name with no dot, or with nothing after the last one, has none. It is compared as ASCII with case ignored. No other character counts as one of these letters, whatever it looks like, and nothing is trimmed. So `photo.jpg.aexe` is a program, and a name with a Cyrillic "а" in "aexe" has no native extension.
- **How the contents are read:** the service opens the file once. It reads the 128-byte header there, which ONBF-R1 allows before a signature is checked, and looks at the magic and the profile. Contents that begin with the magic are the container, whatever follows; a file too short to hold it is not. Everything later uses that same open file, and its contents may not change between the check and the use: the task that builds each service says how (a sealed copy, or a file that nobody may write meanwhile). So a file swapped or renamed after the check gains nothing. The name is the one the file was opened by, as the file service gives it, not text from the caller.
- **The profile is trusted only after the signature.** The check may refuse a file on an unproved profile, and never accepts one on it. Signature verification follows as before, and it binds the profile (§4.5, §7.1).
- **No way past it.** The message says what the file really is and that it was not opened. It offers no "open anyway". It may show the right name and offer to rename the file. Renaming does only that. Opening is a separate act, on a file that is then shown as what it is.

### N5. Where the check lives

- **In the services that act on a file by its name:** the one that decides what opens a file, the Loader Service when it starts a program or tries an application from a file, the Package Service's `inspect`, and the Device Service when a driver is added from a file. The desktop, the file manager, the shell and the terminal all go through them, as SDK clients.
- **Written once,** as one function in one library that all four use, with one set of tests.
- **Not in the kernel, the boot loader or the container's parser.** They see bytes and handles and no name. The boot loader reads the kernel and the release manifest from fixed places, and their signed contents decide.
- **No application may claim a native type.** The Package Service refuses a manifest whose `file_types` names one of N1's extensions or the container's type. Otherwise an application could make itself what opens every program.

### N6. What the check does not cover

- **A file read as data.** Copying, moving, deleting, backing up, scanning or sending a file is never refused for its name, or nobody could remove or examine a bad one. The same holds when a person picks the application that shall open it: that application reads the bytes, and nothing runs.
- **What is installed.** An installed program is started by its identity, and its contents are content-addressed blobs, which have no name. Their profile comes from the signed record that lists them.
- **An installer's payloads,** which have no file name. The signed manifest gives each one's profile and root, and each is verified against them (§6.3).
- **Files inside a sealed application or driver package.** One signature covers the whole tree, and the signed manifest says which file is started. The loader checks that file's own profile, not its name. `onbf-pack` refuses to build a package in which a file's name and contents disagree, so an honest publisher cannot ship one by mistake. A file copied out of a package is an ordinary file again, and N4 holds.
- **A request that carries an open file and no name.** There is nothing to disagree with. The signature, the capability and the consent screen decide, and the consent screen shows what the signed contents say.

### N7. A shown name cannot hide its extension

N4 compares bytes, but a person reads the screen. Characters that change the direction of text can make a name that ends in `.aexe` look as if it ended in `.jpg`. N4 lets that file through, because its name and its contents agree.

- **The extension is drawn on its own,** after the name, as a separate piece of text with its own left-to-right direction. Nothing in the name can move it, cover it or shorten it.
- **A long name is shortened before its extension,** which always stays whole.
- **Where:** wherever a person sees the name of a program, a library, an installer, an application or a driver package. That includes the file views, the open and save dialogs, the consent screen and N4's message.
- **The characters are not refused.** Honest names in Arabic, Hindi and Telugu must keep working, so the answer is to keep the two texts apart.
- **Its tests,** with the desktop's file views (M8): names that hold direction controls, and honest names in Arabic, Hindi and Telugu.

### Why, and what it costs

**Alternatives.**
- (b) The contents decide, and the name is ignored. This is the rule today. It is as safe for the machine, but a person sees a picture's name on a program.
- (c) The name decides. A renamed file then runs as whatever its name says. Never.
- (d) The check in the container's parser or the kernel. Both would need names, which neither has, and the parser would take unsigned input it does not need.
- (e) A warning with "open anyway". People learn to press it, and no honest file needs it.
- (f) For N7, refusing a name that holds a direction control. It would refuse honest names too, and a long name cut short would still hide its extension.

**Trade-offs.** A file that something renamed, such as a download saved under a wrong name, must be renamed before it opens. Every open by name reads the first 128 bytes before it knows what the file is.

**Evidence.** The public lists of file extensions, read on 2026-12-03, and their limits: the decision sheet, item 461. No test with people has been made.

**Performance cost (ADR-0018 V3).** Unmeasured, owed (CL69): for each request by name, one read of the file's first 128 bytes, and one comparison. N7 draws a name as two pieces of text in place of one. Nothing on the path of an installed program, a page fault or a system call.

**Migration consequences.** None for users, because nothing has shipped. `docs/spec/ONBF.md` §1, §4.2, §6.2, §8.3, §8.4 and §9.1 take the names and N4 to N6 when they are applied.

## Amendment 2 (Accepted, 2026-12-10, by the owner, as item 535): the formats' brand-free names

**This amendment replaces Amendment 1's names (item 463).** Amendment 1 above is kept as it was accepted, with the names of its day. For the formats' names, read this amendment, not Amendment 1's N1 to N3.

**Status: Accepted** by the owner on 2026-12-10, as item 535, on the Founder session's recommendation. It records the names the rename applies (TASKS item 263):
- owner item 523, "Brand-free names", and owner item 526, the set, with `.drvpkg` for driver packages;
- the Founder session's items 527 and 528, under item 440.

It replaces Amendment 1's N1 to N3. N4 to N7 stand, read with V1's extensions (V4). `docs/engineering/EARLIER_NAMES.md` gives each earlier name's new form.

### V1. The container's name and the extensions

The container is VNBF, the Verified Native Binary Format. Profile numbers and contents stay as they are. The names for people carry no product's name (item 527 (5)).

| ID | Profile | Extension | Name for people |
|---|---|---|---|
| 1 | EXE | `.program` | Program |
| 2 | LIB | `.shlib` | Shared Library |
| 3 | APP | `.sealedapp` | Application |
| 4 | PKG | `.installer` | Software Installer |
| 5 | DRV | `.drvpkg` | Driver Package |
| 6, 7 | KRN, SYS | `.vnbf` | none |
| 8 | SYM | `.syms` | none |

- **Interface sources** use `.iface`. They are text, not a profile of the container.
- **The container's tools and crates** follow its letters: `vnbf-pack`, `vnbf-format`, `vnbf-merkle` and `vnbf-sig-1` (item 527 (3)).

### V2. The bytes that carry the letters

- **The magics.**
  - The header's magic is `89 56 4E 42 46 0D 0A 1A`.
  - The other magics are `VNBFSIG1`, `VNBFKEY1` and `VNBFTKEY`.
  - The Merkle root's label is `VNBF-MERKLE-1`, 13 bytes.

  Every length stays, so no offset moves. `format_major` stays 1, because nothing has shipped. No reader accepts an earlier magic (VNBF-R6).
- **The signatures' contexts** are `vnbf/1/<role>` (item 527 (1)).
  - The roles that are the operating system's own begin "system-": `system-driver-attest`, `system-kernel`, `system-release`, and `system-boot-program` (errata EX2, owner item 447).
  - "system-" keeps the line between the system's roles and third parties' (`publisher`, `notary`).
  - The key certificate's context is `vnbf/1/vkc` (item 528 (8)).
- **The format's other names** (item 528 (2)):
  - VCBOR-1, the VNBF CBOR profile;
  - VKC, the Key Certificate;
  - VSUITE-1 and VSUITE-1R, the signature suites.

  Item 527 (2)'s lists and its four-character minimum are for file extensions only, not for these names.
- **The interface language** is VIDL, the Versioned Interface Definition Language (item 528 (9)). Its sources keep `.iface` (V1).
- **What is made again.** The header's magic is inside the content digest (§4.5), and the label is inside every root (§4.6). So the rename's remake makes every root, digest, signature, signed vector and stored fixture again, with the interfaces' fingerprints and IDs. It makes them once, with one AI review of them all (item 528 (11)).

### V3. How a new native file type gets its extension

This replaces N3 (item 527 (2), as the brief's §4 words it). It needs a written specification and a decision of its own. Its extension is:
- a clear English word or abbreviation;
- at least four characters, in lower case;
- free of the letters of any product, owner or company.

It is checked on the day against file(1)'s magic database, Wikipedia's lists of extensions and of signatures, IANA's media types and a public directory of extensions, and by a web search. The search is needed because the lists miss some platforms' own conventions. None is reserved in advance.

The first rule (a specification and a decision of its own) and the last (none reserved in advance) are kept from item 462 (3) by the Founder session's reading of 2026-12-10, under item 527 (6). They stand on that reading, not on item 462 (3)'s own force, since 462 fell with item 461.

### V4. N4 to N7, with these names

N4 to N7 stand as accepted (item 463), with V1's extensions in place of N1's:
- `.vnbf` stands for KRN and SYS, and each other extension of V1 stands for one profile;
- N4's `.anidl` is `.iface`;
- its example `photo.jpg.aexe` is `photo.jpg.program`, and its Cyrillic letter is one inside `program`;
- N5's refusal of a manifest whose `file_types` names a native extension covers V1's seven.

Nothing else in them changes. They are built with the services that open, start and install files (M6 and M7), and N7 with the desktop's file views (M8).

### Why, and what it costs

**Alternatives.**
- **(a) Amendment 1's set.** Item 461 chose it. It was replaced on 2026-12-10 by items 523 and 526, after the product's name changed again (owner items 519 to 522). A set built on the product's letters must change whenever the name does.
- **(b) A set beginning with the new name's first letter.** The Founder session recommended it, and the owner chose brand-free names instead (item 523).
- **(c) `.driver` for driver packages.** The brief recommended it, and the owner chose `.drvpkg` (item 526).
- **(d) For the contexts:**
  - `vnbf/1/<role>` with the prefix dropped;
  - `native/vnbf/1/<role>`, with a first namespace segment.

  The brief's §3.3 recommends "system-" instead. The format's name already separates the domain, and the prefix keeps the line between the system's roles and third parties'.

**Trade-offs.**
- **Gain:** a brand-free name ties no file type to a product, so the next change of name leaves the formats alone.
- **Cost:** a common word is likelier to be used elsewhere. V3's check looks for that, and the brief's controls show that the lists alone miss some uses (its §2).
- **What was not done:** no trademark search. Whether a name is free to use is the attorney's question.

**Evidence.** The Chief Researcher's briefs of 2026-12-10:
- "Brand-free names for the native formats: candidates, collisions, recommendations";
- "Brand-free names for the interface language and the filesystem's magic".

They record the lists and versions read, and the web searches made. The first comes to `docs/research/` with this amendment (item 527 (6)).

**Performance cost (ADR-0018 V3).** None, by construction: only the bytes compared change, on no new path.
- Every magic and label keeps its length and offset.
- The verifier builds each signing context from its own table (S1).

**Migration consequences.** None for users, because nothing has shipped. The rename makes every root, digest, signature, signed vector and fixture again, and no reader accepts an earlier magic. `CLAUDE.md` 7.11's formats table and `docs/spec/VNBF.md` carry the names.
