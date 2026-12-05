# The standards baseline and the watch list: the first weekly sweep (2026-12-05)

| | |
|---|---|
| Why | CLAUDE.md §16 and §17 ask that specification revisions be re-checked on the day. The Founder session made a Chief Researcher (CLAUDE.md §1 role 27, under role 67's rules) on 2026-12-05, with a weekly sweep of a watch list as one of its duties |
| Who and when | The Chief Researcher session, an AI session (Claude). Read on 2026-12-05 between 04:50 and 06:30 UTC. No person has checked it |
| Sources | Each item's official page or interface, named in §1, read with a plainly named `curl` or, for two vendor sites, the desktop app's browser. Searches only where an official page refused the reader. Nothing was downloaded and kept, and no agreement or terms were accepted |
| Result | §2. No baseline revision in CLAUDE.md §17 is contradicted by what was read. Some newer releases exist (§2.1), and two items could not be read at their official pages (§2.3). Nothing here is a decision |
| Kept out of the repository | Every document's text. What follows is in this project's words |

## 1. The watch list: where each item is, and how its revision is checked

"Baseline" is what CLAUDE.md 7.10 §17 or the tree pins. The check is what a sweep reads; where it failed on 2026-12-05, the fallback is named.

| # | Item | Baseline | Official address | How the revision is checked |
|---|---|---|---|---|
| W1 | UEFI | 2.11 | `https://uefi.org/specifications` | The page lists the current UEFI, PI and ACPI versions. On 2026-12-05 it answered 403 with a Cloudflare bot check to `curl` and held the desktop app's browser at the same check, which no session tries to pass. Fallback: the UEFI Forum's press releases, which Business Wire carries, found by search; or the owner's own look at the page |
| W2 | ACPI | 6.6 | The same page; HTML at `uefi.org/specs/ACPI/<version>/` | As W1 |
| W3 | PCI Express | 6.4 and 7.0 | `https://pcisig.com/specifications` | 403 to `curl`. Fallback: PCI-SIG's announcements as reported by the press. The specifications are for members and are paid; none is read (item 95) |
| W4 | NVMe Base, NVM Command Set, PCIe Transport | 2.4, 1.3, 1.4 | `https://nvmexpress.org/specifications/` | The page names the current set and its release date |
| W5 | USB4 | v2.0, November 2025 edition | `https://www.usb.org/document-library/usb4r-specification-v20` | The archive's file name in the page's list, and the page's date |
| W6 | USB Power Delivery | Revision 3.3 Version 1.0 | `https://www.usb.org/document-library/usb-power-delivery` | "Revision R Version V" in the page's text |
| W7 | Thunderbolt 4 and 5 | not public | Intel, under licence | No check. Reading its licence is the owner's act (CLAUDE.md §35) |
| W8 | Vulkan | 1.4 | `https://registry.khronos.org/vulkan/`; tags of `github.com/KhronosGroup/Vulkan-Docs` | The newest tag's name, `v1.<minor>.<patch>`, through GitHub's public interface |
| W9 | Unicode | 18.0 | `https://www.unicode.org/versions/latest/` | The page's title |
| W10 | TPM 2.0 Library | Version 185 | `https://trustedcomputinggroup.org/resource/tpm-library-specification/` | "Version N – month year" in the page's list |
| W11 | TCG PC Client specifications | "current" (not pinned) | TCG's pages for the Platform Firmware Profile and the Platform TPM Profile | The version and revision on each page. Not read on 2026-12-05; the next sweep records them |
| W12 | TUF | 1.0.37 | `github.com/theupdateframework/specification` | Its newest tag, through GitHub's public interface |
| W13 | x86-64 psABI | `master` at `e1ce0983`, 2025-03-12 | `gitlab.com/x86-psABIs/x86-64-ABI` | The newest commit on `master`, through GitLab's public interface (`/repository/branches/master`) |
| W14 | FIPS 180-4, 198-1, 202, 204, 205; SP 800-208, 800-90A Rev. 1, 800-90B, 800-90C | as listed in §17 | `https://csrc.nist.gov/pubs/<fips or sp>/<number>/…/final` | Each page's publication date, its "Supersedes" or "Withdrawn" line, and its dated planning notes. A draft successor sits at `…/ipd` |
| W15 | RFC 8032, 8949, 8878 | as listed | `https://www.rfc-editor.org/rfc/rfc<N>.json` | Its `obsoleted_by` and `updated_by` fields; errata at `rfc-editor.org/errata/rfc<N>` |
| W16 | IEEE 802.11-2024 with 802.11be | as listed | `https://standards.ieee.org/ieee/802.11be/7516/` | The standard's status and dates on the page |
| W17 | Bluetooth Core | 6.2 or later | `https://www.bluetooth.com/specifications/specs/core-specification/` | "Core Specification X.Y Adopted" in the page's text |
| W18 | Rust | 1.100.0 (CLAUDE.md §8) | `https://static.rust-lang.org/dist/channel-rust-stable.toml`; `RELEASES.md` on the `stable` branch of `github.com/rust-lang/rust` | The `[pkg.rust]` version line, and the release's notes. Reported only: an upgrade is a §15 task |
| W19 | QEMU | 11.1.3 (`.github/ci/install-qemu.sh`); the Windows job takes 11.1.0 | `https://download.qemu.org/` | The newest tarballs and their dates (`Last-Modified`) |
| W20 | OVMF (the firmware QEMU carries) | what QEMU 11.1.3 bundles | QEMU's `roms/edk2` at each release tag, through GitLab's interface; `github.com/tianocore/edk2` releases | The submodule's commit at the tag, placed against EDK II's stable tags |
| W21 | Intel SDM and the ISE reference | SDM -093 | `https://cdrdv2.intel.com/v1/dl/getContent/<id>` for 671436, 671110, 671447, 671098 and 671368 | A `HEAD` request only: the file name carries the order number and the revision |
| W22 | AMD APM | as cited in the records | `POST https://docs.amd.com/api/khub/clustered-search` | Each volume's `Revision` and `Release_Date` (24592, 24593, 24594, 26568, 26569, 40332), and the IOMMU specification's (48882; its record's `isLatest` field says whether a revision is the newest) |
| W23 | AMD product security | — | `https://www.amd.com/en/resources/product-security.html` | The bulletin table, read in the desktop app's browser (the site refuses a plain reader); bulletins that name Zen 5 or the kernel's concerns are read |
| W24 | Intel product security | — | `https://www.intel.com/content/www/us/en/security-center/default.html` | As W23. Not read on 2026-12-05 |
| W25 | Processor errata | — | Intel's specification updates per family; AMD's revision guides (docs.amd.com, as W22) | Revision and date of each document for a family in the declared scope. Not read on 2026-12-05 |
| W26 | GitHub Actions | runner labels `ubuntu-24.04`, `ubuntu-26.04`, `macos-26`, `windows-2025`; actions pinned by commit | `github.com/actions/runner-images`, issues labelled "Announcement" | Open announcements, through GitHub's public interface; each checked against the labels the workflows name |

## 2. What the first sweep found

### 2.1 Newer than the baseline or the records

| # | Item | Found | Source and date read | Kind |
|---|---|---|---|---|
| F1 | Bluetooth Core | **6.3** is adopted. Press coverage of it is dated 2026-05-07 | W17's page, 2026-12-05 | Document. §17 already allows "6.2 or later"; it is to be re-verified when Bluetooth work starts |
| F2 | Rust | **1.100.1**, dated 2026-11-27 in its notes. One library fix: some types had stopped being seen as iterators (rust-lang/rust issue 166229) | W18, 2026-12-05 | Document. Reported only (§15). The next minor release would fall about 2026-12-24 on the six-week cycle: an estimate, not a published date |
| F3 | QEMU | **11.1.4**, tarball dated 2026-12-01. **11.2.0-rc3**, 2026-12-04; 11.2.0 itself is not out | W19, 2026-12-05 | Document |
| F4 | OVMF in QEMU | 11.1.3 and 11.1.4 carry EDK II commit `4dfdca63`, which is `edk2-stable202408` plus one commit. 11.2.0-rc3 carries `2970e569`, which is `edk2-stable202608`. So moving to QEMU 11.2 changes the test firmware as well, and the boot checks written against 11.1.3's output would need to be re-run | W20, 2026-12-05 | Document; the consequence is an inference |
| F5 | EDK II | The newest stable tag is `edk2-stable202611`, published 2026-11-23. The records name `edk2-stable202608` as the newest (`2026-11-10-kernel-random-numbers.md`, read that day) | W20, 2026-12-05 | Document |
| F6 | Intel ISE reference | **319433-063**, file dated 2026-11-13. The records cite -062 | W21, 2026-12-05 | Document |
| F7 | AMD bulletin AMD-SB-3055 | CVE-2026-0004, first published 2026-11-10: a transient-execution weakness through which code on the system may infer data in the L1 data cache across privilege boundaries (CVSS 4.0 score 5.7). The part of the affected list that was read names EPYC 9005 and 8005 (firmware TurinPI 1.0.0.B, 2026-07-10) and EPYC Embedded 2005 (Fire Range); AMD marks an OS update as part of the mitigation. The whole list was read later the same day: it names no Ryzen product. See `2026-12-05-amd-sb-3055-tsa.md` | W23, the bulletin's page, 2026-12-05 | Document. What an OS must do for it is not established here; it bears on ADR-0017 |
| F8 | Other AMD bulletins of 2026-11-10 | AMD-SB-7073 (transient scheduler attacks on Zen 5), AMD-SB-7076 (a brief on cross-core covert channels through the on-chip network), AMD-SB-3060 (an out-of-bounds read of the device table by the IOMMU), AMD-SB-4018 (Ryzen, November 2026) | W23's table, 2026-12-05 | Titles and dates only; not read |
| F9 | GitHub Actions | The `D:` drive of Windows images moves to ReFS from 2026-11-30 (runner-images issue 15315). The project's Windows jobs passed on 2026-12-04 and 2026-12-05; whether those runs were already on ReFS was not checked. Three other announcements do not touch the labels the workflows name: `windows-2025-vs2026` deprecation from 2026-12-01 (15373), `ubuntu-latest` moving to 26.04 (14748), macOS 15 images (15456) | W26, 2026-12-05; `gh run view` of the project's runs | Document and observed CI result |
| F10 | RFC 8878 | Updated by RFC 9659 (September 2024), which turns its window-size limit into a requirement for HTTP's content coding. Not new, but not in the records. ONBF's use of Zstandard is not HTTP, so it looks outside the project's use; that reading is for Architects to confirm | W15, 2026-12-05 | Document; the applicability is an inference |

### 2.2 Unchanged

Unicode 18.0.0. TPM 2.0 Library Version 185 (March 2026). TUF v1.0.37. The psABI's `master` at `e1ce0983` (2025-03-12). The NVMe 2.4 set, released 2026-08-04. USB4 v2.0 (the download is still the November 2025 file). USB PD Revision 3.3 Version 1.0. Vulkan 1.4 (newest tag `v1.4.370`). IEEE 802.11be, active, published 2025-07-22. RFC 8032 and 8949, neither obsoleted nor updated. Intel's SDM at -093 (files dated 2026-09-24). AMD's APM: Volume 2 at 3.46 and Volume 3 at 3.39 (2026-10-28), as the records cite; the combined Volumes 1 to 5 at 4.11 (2026-10-29).

NIST: no final publication on the list changed. Their pages carry planning notes the sweep keeps watching:

- FIPS 198-1: NIST proposed in 2025 to withdraw it and move its content to SP 800-224, which is still the initial public draft of 2024-06-28.
- FIPS 180-4 is to be revised (note of 2023-03-07), and FIPS 202 updated (note of 2025-03-13). No draft successor was found at the addresses tried.
- FIPS 204: a list of minor issues to be corrected in a later revision (note of 2026-07-31).
- SP 800-90B: two errata to be corrected later (note of 2025-05-29).

### 2.3 Not verified on 2026-12-05

- **UEFI 2.11 and ACPI 6.6 (W1, W2).** The official page refused both readers (§1). The copies the project has, which the owner downloaded in person and which stay out of the repository, are UEFI 2.11 (title page 2024-11-21) and ACPI 6.6 (2025-05-13): the copies we have, not confirmed as the newest today. From now on a sweep checks a local copy first and asks the Founder for anything not here. Searches found no announcement of a UEFI 2.12 or an ACPI 6.7. The UEFI Forum published a white paper on post-quantum updates on 2026-04-29 that describes changes still to be finalized; it was seen as a search result only. The baseline is therefore unconfirmed today, not contradicted.
- **PCI Express (W3).** pcisig.com refused the reader. The press reports PCIe 8.0 at draft 0.5 for members since May 2026, with a final release aimed at 2028. No newer final revision than 7.0 was found.
- **TCG PC Client specifications, Intel's advisories, processor errata (W11, W24, W25).** Not read in this first sweep. One listing only: a docs hub search for §2.4 also returned AMD's revision guides for family 1Ah models 00h–0Fh (58251) and 10h–1Fh (58730), both at revision 1.30 of 2025-09-30. Their content was not read.
- **The owner's word on the local copies (2026-12-05, through the Founder).** The owner says the copies of UEFI 2.11, ACPI 6.6, NVMe Base 2.4, NVM Command Set 1.3 and NVMe over PCIe Transport 1.4 in the specifications folder are the latest. That is the owner's statement, not a reading of the publishers' pages. A later sweep may confirm each on its publisher's own list page, reading the page only.

### 2.4 Where the local copy of AMD's IOMMU specification came from

Read on 2026-12-05 at about 07:10 UTC, for the Founder.

- **The copy.** `48882_3.11_IOMMU_PUB.pdf` in the specifications folder is 7,705,637 bytes, SHA-256 `f7c375a15db5ed63de760356867211063d164a2ed59f2d38613daec95894ce22`. Its source is a Linux repository, per the owner: it is a vendor document that a Linux site hosts, not Linux source.
- **AMD's own record.** AMD's docs hub (W22) lists the document as `48882pub`, revision 3.11 English, released 2026-04-08, file name `48882_3.11_IOMMU_PUB.pdf`, content size 7,705,637 bytes. Its `isLatest` field is true, so 3.11 is AMD's newest revision today.
- **AMD's file, by headers only.** A `HEAD` request to the record's content address fetched no body. AMD's server answered 200 with an `ETag` equal to the copy's SHA-256 above, and `Last-Modified` of 2026-04-08 22:03:53 GMT. No agreement was shown or accepted.
- **What that shows.** The local copy matches AMD's own file in size, name and date. AMD's server gives, as its tag for the file, the same SHA-256 as the copy. That is a match through AMD's own headers, not a hash the project computed over a file it took from AMD. A server's `ETag` is its own choice of tag; that this one is a SHA-256 is an inference from its form and from its equality with the copy's hash.

## 3. What stays open

- Whether F7 asks anything of the kernel beyond ADR-0017's current measures: a research request, if Architects or the R&D lead want it answered.
- Whether the pinned QEMU moves to 11.1.4 or, once released, 11.2 (F3, F4): Architects' call; the sweep reports only.
- W1 and W2 at their official page: the owner's word of 2026-12-05 (§2.3) replaces the request for new downloads. A later sweep may still read the publishers' list pages.
