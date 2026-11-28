# ONBF v1.0: the readings ONBF's second parser applies (TASKS item 164)

| | |
|---|---|
| Document | `tests/onbf-nversion/READINGS.md` |
| Date | 2026-11-28 |
| Applies to | `docs/spec/ONBF.md` v1.0 (design), with `ONBF-errata.md`, `ONBF-manifest-keys.md` and `ONBF-signature-encoding.md` |
| Written by | The session that wrote `onbf-second`, from those four documents alone |
| Status | Readings, not decisions. The owner settles each for ONBF v1.0, through the coordinating session, as one batch for the errata. |

Each entry below is a place where the specification leaves room for more than one reading. ONBF-R6 says a file has exactly one valid reading, so each needs one.

`onbf-second` applies the reading given here, and `VERDICT.md` names it at the rule that applies it. The comparison with the first implementation shows where that one reads a clause otherwise.
- A reading the comparison shows to differ is a disagreement, listed in `known-disagreements`.
- A reading both sides share still needs the owner's word, since the two can agree and both be wrong.

| # | Clause | Where the specification leaves room | The reading applied | VERDICT rule |
|---|---|---|---|---|
| A1 | Key registry: "Top-level keys" and "Profile requirements" | The first table lists EXE and LIB under keys 1–5 (and reserves keys 6–23 for their fields); the second gives EXE, LIB, APP, PKG, DRV and SYS only key 0, with no optional keys. Both cannot hold. | The second table: those six profiles' manifests hold key 0 and keys ≥ 1000 only, so an EXE or LIB manifest with key 1 is refused. | §4.7, schema |
| A2 | Key registry, `toolchain` (key 2) | Its four sub-keys are listed, but not which are required. | All four are required: in KRN, and in SYM when key 2 is present. | §4.7, schema |
| A3 | Key registry, `cet` (key 4) | Its two sub-keys are listed, but not which are required. `ibt` "must be `false`"; `shstk` is "`true` by default". | Both are required. `ibt` must be `false`; `shstk` may be either value. | §4.7, schema |
| A4 | Key registry, `entry` (key 5): "inside a SEGMENT that is readable and executable" | Whether "inside" means the segment's file-backed bytes or its whole memory, `mem_size`. | The file-backed bytes, `[mem_offset, mem_offset + content_size)`, as errata P3 rules for the ELF input's `e_entry`. | X2 |
| A5 | Key registry, `build_id` (key 1): "SHA-256 of the concatenated content of all SEGMENT sections, in table order" | Whether a reader checks the definition, or only takes the value. | Checked: a KRN image whose `build_id` differs is refused. | X1 |
| A6 | Signature encodings S3, `version`: "text, SemVer 2.0" | Whether the grammar is checked, or only that it is text. | Checked against Semantic Versioning 2.0.0's grammar. | B5 |
| A7 | §7.1, entry key 8 `log_proof`: "reserved: transparency-log inclusion proof (phase 2)" | Whether a v1 entry may carry key 8. | Reserved means absent in v1: an entry with key 8 is refused. | B3 |
| A8 | §7.1 entry keys 1–7; S3's statement keys 0–6 | Which keys are required. V1 makes an empty chain meaningful. | Every one is required. `chain` must be present and may be the empty array. | B3, B5 |
| A9 | §5, "an unknown key at 1000 or above is an optional extension and is skipped" | Whether a skipped value must itself be valid OCBOR-1, and whether it counts toward the limits. | It must be valid: shortest forms, no floats or tags, valid UTF-8, unsigned map keys in strictly ascending order. It counts toward the depth and item limits. NFC is not checked. | O5, O8 |
| A10 | §7.1, `Entry = le32 entry_size ‖ OCBOR map` | Whether `entry_size` counts its own four bytes, and whether the map must fill it. | It counts the map alone. The map fills it exactly, and the entries fill the block exactly. | B2 |
| A11 | §6.1 "1–16 SEGMENT sections" (EXE and LIB); §6.5 KRN; errata G4 | How many SEGMENTs a KRN image holds. | At least one, which `entry` needs anyway. The 16-segment limit is EXE's and LIB's alone (G4). | T2 |
| A12 | §4.4's "Profiles" column | Whether it lists what a profile may hold, or only describes typical use. Also whether MANIFEST's place in the table is fixed. | It is a list of what is allowed: a kind outside its profiles is refused, so STRINGS in a KRN image is. MERKLE is allowed everywhere ("any"). MANIFEST may stand anywhere in the table. | E1 |
| A13 | Errata C9, "referenced by exactly one section"; errata P7, MERKLE sections "placed after RELOCS in segment order" | What references a MERKLE section, and whether it must stand after its referrer. P7 is a packer's reading (`onbf-pack`, sections): whether it binds a reader too is for the owner to rule. | A section's `merkle_index`, under integrity 1, from anywhere in the table: P7 is read as binding the writer, not the reader. | E10 |
| A14 | §4.6 step 1, "split the content" | Whether the tree covers `content_size` bytes or the segment's memory, `mem_size`. | `content_size` bytes: the content, not the zero-filled tail. | §4.5 |
| A15 | §4.3 integrity 3, "nested images only, asserted by the caller"; errata C11 | What a top-level image with integrity 3 is. | Refused, unless the caller declares the image nested (the mode `nested`). | E9 |
| A16 | §4.2, `signature_block_offset` 0: "allowed only for an image covered by a verified parent, or in developer mode" | Whether the parser refuses an unsigned image, or its caller does. | The caller does. The parser accepts an unsigned image and renders `sigblock none`; developer mode is policy. | §4.3 |
| A17 | §7.2, S2: "a role must use its required suite" | Which suite each role requires. §7.2 names OSS-1R for "root, kernel and release keys". | Strict: publisher, notary and origin-driver-attest (roles 1–3) use OSS-1; origin-kernel and origin-release (roles 4–5) use OSS-1R. | B4 |
| A18 | §5, "text ≤ 64 KiB" | Bytes or characters, and whether 64 KiB is allowed itself. Byte strings have no limit of their own. | 65,536 bytes, inclusive. A byte string is bounded only by the manifest's 1 MiB. | O4 |
| A19 | §4.3, `merkle_index`: "Index of the MERKLE section when `integrity = 1`; otherwise `0xFFFF_FFFF`" | Whether "otherwise" binds a MERKLE section itself, and integrity 0, 2 and 3. | It binds every section whose integrity is not 1, MERKLE sections included. | E10 |
| A20 | Errata C7, "`mem_size = content_size` … for a non-SEGMENT section" | Whether MERKLE sections are among them. | Yes: every section that is not a SEGMENT. | E8 |
| A21 | §4.3 MAPPABLE; §4.4; §6.2 IMAGE_FS; errata C6, C8, P7 | Which kinds may be MAPPABLE. C6 makes SEGMENT MAPPABLE, and §6.2 maps IMAGE_FS's files straight from the page cache. | SEGMENT (which must be) and IMAGE_FS (which may be). Every other kind is refused with MAPPABLE. | E4 |
| A22 | §6.1, "Permissions are exactly one of R, RW (optionally RELRO) or RX" | Whether this, written under EXE and LIB, binds KRN's SEGMENTs too. | It binds every SEGMENT in every profile. | E3 |
| A23 | §4.1, "the signature block: last item, ends exactly at EOF"; ONBF-R6, "trailing or unreferenced bytes are rejected"; C3 | Where an unsigned image ends: at its last section, or rounded up to 8 bytes. | Exactly at the end of its last section. | L4 |
| A24 | §6.1, "RELR-style: an address word followed by bitmap words that cover the next 63 slots"; P5; P7, "the greedy SHT_RELR encoding" | The word size, the byte order, the marker bit, and what "greedy" means. §6.1 implies u64 words (`*(u64)`); the rest rests on SHT_RELR by name, in a packer reading. The coordinating session records this as a gap. | Little-endian u64 words. Bit 0 clear is an address; bit 0 set is a bitmap whose bits 1–63 cover the 63 slots after the running base. Greedy: no empty bitmap, and no address word that a bitmap could have reached. Every slot lies inside a writable SEGMENT's memory. | R1–R6 |
| A25 | §4.4; ONBF-R6 | How many sections of each kind a table may hold. Only MANIFEST is "exactly one". | At most one each of STRINGS, RESOURCES, RELOCS, IMPORTS, EXPORTS, TLS, UNWIND, IMAGE_FS and DEBUG_LINK. Any number of SEGMENT, MERKLE, PAYLOAD, FIRMWARE and DWARF, within the other limits. **For STRINGS and RESOURCES this is an addition, from R6, not a reading:** no clause limits them, but two of either would give an image two readings of which table to use. For the other seven it is a reading from their singular use in §4.4 and §6. It goes to the owner as an addition. | T3 |
| A26 | Errata G1; key registry, key 25: "One `[section_index, name]` pair per DWARF section" | Whether each DWARF section must be named, and whether each index must name a DWARF section. | Both: the pairs' indices are exactly the DWARF sections' indices. | X3 |
| A27 | §4.3 `compression`; errata C14 | Whether a compressed section may store no bytes. | Never: with compression 1, `stored_size` is at least 1. By C14 its content is never empty either: only a SEGMENT may be, and a SEGMENT is never compressed. | E5 |
