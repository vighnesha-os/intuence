# Statement of authorship

**This is a corrected version, and it is not signed yet.** The last section says what changed and why.

I am VIGHNESHA, the founder of Arnava OS, the operating-system project in this repository. It was first called Origin OS and then ORIGINS, and its files still carry those names. This statement says how the project was written.

## Who wrote what

**AI tools wrote almost all of it.** The source code, the tests, the specifications and most of the documents were written by Anthropic's Claude models, working as coding agents. At commit `c4868dd7` of 1 December 2026, the main branch had 2,229 ordinary commits. Of these, 2,201 (98.7%) carry a line naming a Claude model.

**The other 28:**

- Twelve are the public file index, which the provenance record says OpenAI's Codex wrote.
- The four logo and banner commits of 28 November 2026 were made with ChatGPT: it researched and asked me questions, and I decided. They carry my sign-off.
- ChatGPT was used for some of the other 12 commits without an AI line too, and the records do not show which.

The Arnava wordmark and the earlier atom logo were also made with ChatGPT. All 2,229 commits are under my account, and none names another human author.

**My part is design and decisions.** The project works under a written directive, [`CLAUDE.md`](../CLAUDE.md). I own it and accepted each revision, and AI sessions drafted much of its text. Decisions are recorded in the [decision sheet](engineering/OWNER_DECISIONS.md).

Until 1 December 2026, most reserved decisions were mine, merges included, and some I had delegated by name. Since then, an AI session makes day-to-day decisions on my behalf, merges included, within written limits. Its decisions are recorded as its own. Spending, legal acts, anything said outside the project in my name, and anything that cannot be undone stay with me.

## What has been reviewed

- **No person has reviewed the code line by line.** That includes the kernel's privileged core, the boot loader and the cryptography. Every code review so far was made by an AI session.
- I look at parts of the code when I need to. I have not reviewed pull requests as a code reviewer.
- There has been no external security audit.
- The kernel has run only in virtual machines. On rented hardware, the boot loader started and stopped before handing over to the kernel.

## Other projects' source code

**The rule.** The directive forbids copying or translating other systems' code. Since 10 November 2026 it also says that a session which reads reference code does not write the code that follows from it.

**What was read first.** From 8 to 10 November 2026, mostly before that second rule, AI sessions read other projects' source code, and some of them then wrote this project's. The sessions that wrote the IOMMU drivers had read QEMU's files for them. The licences were not recorded then. Read later, they are:

- **QEMU:** 36 files of code, some in full and some only searched. Seventeen are under the GPL, seven under the LGPL and ten under the MIT licence. One states no licence, and one was searched only for the names of events.
- **Linux:** two files for processor numbers, under the GPL, and some changes and discussions. Other files were read to see which devices Linux supports.
- **EDK II:** five headers and one build file, under BSD-2-Clause-Patent, and a comment and some changes. Two of the headers describe a firmware service that the project's code does not use yet.
- **`linux-support`, a Rust library:** one file, for what a PCI register does. Its package site gives AGPL-3.0.
- **Emulators and test tools:** on 9 and 10 November, research sessions also searched the source of QEMU, EDK II and several other projects, mostly a few lines at a time. They wrote notes and no project code.

Sessions have also read parts of the source of tools the project uses, such as Loom and Cargo. TASKS item 224 names them.

**What was read under the second rule.** On 19 November, one AI session read 48 files of ACPICA, a widely used library for the ACPI standard, in whole or in part. It wrote down facts about how it behaves. Its licence is BSD-3-Clause or GPL-2.0, and the project relies on the first. Another session wrote part of the ACPI interpreter from those notes and the specification, without ACPICA's source.

**Four things to know about it:**

1. The first published version of the Intel IOMMU driver had two short lists with the same entries, in the same order, as a QEMU header under the GPL, `intel_iommu_internal.h`. The entries are Intel's names and codes. The logs of the AI sessions show no opening of that header, so what the code shares with it came from QEMU's other files or from what the AI model already knew. That is not evidence of independent work, because the model was trained on public code. The lists were corrected against Intel's specification the same day, and the first version is still in this repository's history. Two constants in today's test code describe QEMU's values and name QEMU as their source.
2. The graphics protocol's identifier, field order and pixel formats were taken from an EDK II header, because the official page could not be opened. This was recorded at the time.
3. The records show one case where the second rule was not kept. For a component used only in tests, the same session read a QEMU file and wrote the code.
4. One small design choice is close to one in Asterinas, another operating-system project in Rust. Both pack a request to flush the processor's address cache into one 64-bit number in nearly the same way, with the same limit of 32 pages. The code, names and comments differ, and Microsoft has published a similar packing. No log shows that Asterinas's source was opened before this project's code was written. Whether the AI model knew the idea from there cannot be told.

**What was compared.** Eight comparisons have been made, in seven reports. Seven are with files of other projects that the records and the logs name. One, with the central part of Asterinas's source, was my choice. None found copied code in the files compared. TASKS item 224 lists the files that were not compared, with the reasons. An AI session that writes none of the project's code made the comparisons. I have read the reports and accept them as the project's check. No independent expert has reviewed them, and a check like this cannot prove independent authorship.

Two smaller checks came before, both by AI sessions. I signed the one on part of the ACPI interpreter, against ACPICA's files, after reading its report in overview, not in full.

**One idea is borrowed openly.** The kernel's shape, a small privileged framework that alone may use `unsafe` Rust, comes from the published work of the Asterinas project. The [README](../README.md) credits it.

## What this statement does not say

- It does not say that the code is proven original. The models that wrote it were trained on public code, which likely includes the projects named here.
- It is not a legal opinion. My signature here or on the comparison reports is not a review of the code.
- It may not be complete. The records and the logs of the AI sessions on the development computer were searched. They cannot show what a model learned in training, or what was done in other tools.

## Where the records are

- [Authorship facts](engineering/AUTHORSHIP_FACTS_2026-12-01.md), with their dated corrections, and [source provenance](engineering/SOURCE_PROVENANCE.md)
- [The files read and compared](engineering/TASKS.md), item 224
- The seven reports: [IOMMU](engineering/SIMILARITY_IOMMU_2026-12-03.md), [processor](engineering/SIMILARITY_INTERRUPTS_CPU_2026-12-03.md), [clocks](engineering/SIMILARITY_CLOCKS_2026-12-03.md), [bus mastering](engineering/SIMILARITY_BUS_MASTERING_2026-12-03.md), [loader](engineering/SIMILARITY_LOADER_2026-12-03.md), [Loom](engineering/SIMILARITY_LOOM_2026-12-03.md), [Asterinas and the rest of QEMU](engineering/SIMILARITY_QEMU_REST_AND_ASTERINAS_2026-12-03.md)
- The earlier checks: [ACPI](engineering/SIMILARITY_T63_B5_2026-11-19.md), [test component](engineering/REVIEW_T40_2026-11-13.md)

If you find a resemblance to other work, or a sentence here that is not true, please write to vighnesha@proton.me, and I will look into it. For a security vulnerability, use [`SECURITY.md`](../SECURITY.md).

## What changed from the first version

I signed the first version on 3 December 2026, with the words "I read it, I sign". The same day, the logs of the AI sessions were searched, and they showed that parts of it were wrong:

- It said that 18 QEMU files were read. The logs show 36.
- It said that one more QEMU header "was most likely read". The logs show no opening of it.
- It named six comparisons. There are now eight, and the Asterinas comparison is new.
- It counted three EDK II headers. The records name five, and a build file.
- It did not name ACPICA, although it mentioned the check that was made against it.

The first version is in this repository's history.

AI sessions drafted this text from the project's records. I have read it and signed it.

Date: *not signed yet*

Signed: *not signed yet*
