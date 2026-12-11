# The earlier names and what they became

The product's name has been Intuence Operating System since 2026-12-09 (owner items 519 to 522). It was Origin OS until 2026-11-30 and ORIGINS OS after it, and the public pages used Arnava OS from 2026-12-02 (owner item 449). The dated records (the task list, the QA reports and the reviews), the decision sheet and the hand-overs keep the names their entries were written with; this page gives each earlier name's new form.

`cargo xtask rename-product` writes this page from its table (`developer-tools/xtask/src/product_name/table.rs`) and the committed format set (`developer-tools/xtask/src/product_name/formats.toml`), and the product-name gate holds it to them: a change is made there, and the page written again (TASKS item 263).

## The product's names

| Earlier | Now | Decided by |
|---|---|---|
| Origin OS, ORIGINS OS, ORIGINS, Arnava OS, Arnava, and Origin alone, where they name the product | Intuence Operating System, always in full and with no article | owner items 519 to 522; TASKS 263 ruling 1; item 528 (7) |
| an earlier name before Desktop, Server, SDK, UI, Compositor, Setup | Intuence Desktop, Intuence Server, Intuence SDK, Intuence UI, Intuence Compositor, Intuence Setup | ruling 1 |
| OriginFS | IntuenceFS | ruling 2 |
| `origin`, `origins`, `arnava` in any case, in an identifier, a path, a crate, a variable or a log prefix: `origin_frame`, `origin-kernel:`, `ORIGIN_LOOM_DEEP`, `origins-version.toml` | `intuence`, `Intuence`, `INTUENCE` in the same case: `intuence_frame`, `intuence-kernel:`, `INTUENCE_LOOM_DEEP`, `intuence-version.toml` | ruling 3 |
| Origin's, ORIGINS', Arnava's | the system's; the project's before the project's own work (its words, code, decisions and the like) | item 528 (7) |
| `origin.kernel`, `origin.directory`, `origin.core` | `system.kernel`, `system.directory`, `system.core` | item 528 (10) |
| the signing roles `origin-boot-program`, `origin-driver-attest`, `origin-release`, `origin-kernel` and their contexts `origin/onbf/1/origin-<role>` | `system-boot-program`, `system-driver-attest`, `system-release`, `system-kernel` and `vnbf/1/system-<role>` | item 527 (1) |

## The formats' names

Owner items 523 and 526 to 529, by the committed set.

| Earlier | Now | What |
|---|---|---|
| `.ose`, ORIGINS System Executable | `.program`, Program | programs |
| `.osl`, ORIGINS Shared Library | `.shlib`, Shared Library | shared libraries |
| `.oapp`, ORIGINS Application Bundle | `.sealedapp`, Application | applications |
| `.osi`, ORIGINS Software Installer | `.installer`, Software Installer | installers |
| `.od`, ORIGINS Driver Package | `.drvpkg`, Driver Package | driver packages |
| `.osym` | `.syms` | debug symbols |
| `.onbf`, ORIGINS Native Binary Format | `.vnbf`, Verified Native Binary Format | the container |
| `.oidl` | `.iface` | interface sources |
| ORIGINS Key Certificate | Key Certificate | key certificates |
| `ONBF`, in any case: `onbf-pack`, `ONBF-R3` | `VNBF`, in the same case: `vnbf-pack`, `VNBF-R3` | the container's acronym, and its tools', crates' and requirements' names |
| `\x89ONBF\r\n\x1a` | `\x89VNBF\r\n\x1a` | the header's magic |
| `ONBF-MERKLE-1` | `VNBF-MERKLE-1` | the Merkle root's label |
| `origin/onbf/1/okc` | `vnbf/1/vkc` | the key certificate's signing context (item 528 (8)) |
| `ONBFSIG1` | `VNBFSIG1` | the signature block's magic |
| `ONBFKEY1` | `VNBFKEY1` | the key file's magic |
| `ONBFTKEY` | `VNBFTKEY` | the test key file's magic |
| `OCBOR` | `VCBOR` | the container's CBOR profile |
| `OKC` | `VKC` | key certificates |
| `OSS-1`, `OSS-1R` | `VSUITE-1`, `VSUITE-1R` | the signature suites, with their number |
| `OIDL`, ORIGINS Interface Definition Language | `VIDL`, Versioned Interface Definition Language | the interface language |
| `ORIGINFS` | `NATIVEFS` | the filesystem's magic |

## Fixed-width values, chosen by function

Bytes of a fixed width that spelled an earlier name carry values chosen for what they do (item 528 (5)). These are the table's; its hand fixes give the rest, in tests' own code.

| Earlier | Now | What |
|---|---|---|
| `ORIGIN` | `BCRUMB` | the bench breadcrumb in RSI's high 48 bits |
| `ORIGIN` | `TSTOEM` | ACPI's OEM ID in the tables the tests build |
| `ORIGIN7` | `TSTOEM7` | ACPI's OEM ID in the tables the tests build |
| `ORIGINSP` | `TSTSPCR ` | the SPCR test table's OEM table ID |
| `ORIGINFUZZTBL` | `TSTOEMFUZZTBL` | the fuzz seeds' OEM ID and table ID |
| `ORIGIN` | `TSTOEM` | LoadTable's OEM ID, in an AML string |
| `origin ipc proof` | `kernel ipc proof` | the kernel's IPC proof text, 16 bytes |
| `ORIGIN TEST FILL` | `MEMORY TEST FILL` | the reserved-memory test's fill, 16 bytes |
| `ORIGIN NVME LBA` | `MARKED NVME LBA` | the marked partition's block pattern |
| `Origin system A` | `System A` | a GPT partition's name |
| `Origin boot-proof scratch` | `Boot-proof scratch` | a GPT partition's name |
| `Origin data` | `User data` | a GPT partition's name |
| `Origin \u{263A} data` | `User \u{263A} data` | a GPT partition's name |
| `ORIGIN_OS_TYPES_CONTROL` | `OS_MEMORY_TYPES_CONTROL` | the bench's control loader (ADR-0002 Amendment 7's term) |
