# Architecture: a one-page map

This page shows how the pieces of Intuence Operating System fit together, and where each is decided and built. It is a map, not a specification. Where it and an architecture decision record (ADR) differ, the ADR is right.

Some parts below are planned rather than built. [`PROGRESS.md`](../PROGRESS.md) says how far each one has come, and [`ROADMAP.md`](ROADMAP.md) says when each is due.

## The layers

| Layer | What it is | Decided in | Built in |
|---|---|---|---|
| Firmware | UEFI starts the machine, and ACPI describes it. The system reads ACPI's tables and runs its AML methods with its own interpreter | [ADR-0019](adr/ADR-0019-acpi.md) | [`firmware/acpi/`](../firmware/acpi) |
| Boot loader | A UEFI program that loads the kernel image, checks its signatures before it runs, collects the memory map and ACPI's address, and hands them to the kernel | [ADR-0002](adr/ADR-0002-boot.md) | [`boot/`](../boot) |
| Framekernel | The kernel, in two parts. A small privileged framework (`frame/`) is the only code allowed `unsafe` Rust, and only in the files a gate lists. Everything else in the kernel is safe Rust | [ADR-0003](adr/ADR-0003-kernel-m2-m3.md), [ADR-0004](adr/ADR-0004-address-space-layout.md) | [`framekernel/`](../framekernel) |
| Programs | Every program, the system's own included, runs in user mode in its own address space, and starts with no authority it was not given | [ADR-0005](adr/ADR-0005-process-abi-ipc.md) | [`framekernel/`](../framekernel), [`runtime/`](../runtime) |
| SDK | The only way a program reaches the operating system. Interfaces are defined once in the interface language (VIDL), and their code is generated from that definition | [ADR-0011](adr/ADR-0011-native-sdk.md), [VIDL](spec/VIDL.md) | [`sdk/`](../sdk) |
| Services | System services, each an SDK client like any program | [ADR-0011](adr/ADR-0011-native-sdk.md) | [`services/`](../services) |
| Desktop | The native UI toolkit, the compositor and the desktop, in both editions. Planned for M8 | [ADR-0021](adr/ADR-0021-graphics-path.md) (the first pixels) | not yet |

## Inside the kernel

- **Memory.** Physical frames, page tables, a higher-half kernel and a randomised layout: [ADR-0003](adr/ADR-0003-kernel-m2-m3.md) and [ADR-0004](adr/ADR-0004-address-space-layout.md).
- **Processors.** Every processor is started and given its own state, named by a dense index ([ADR-0008](adr/ADR-0008-cpu-index.md)).
- **Scheduling.** Threads are preempted, balanced across processors and given classes and quotas ([ADR-0020](adr/ADR-0020-scheduling.md)).
- **Time.** A monotonic clock that never goes backwards ([ADR-0012](adr/ADR-0012-monotonic-clock.md)).
- **Programs and messages.** Processes, threads, capability handles, channels, ports and shared memory, through numbered system calls whose stable form is the system libraries' C interface ([ADR-0005](adr/ADR-0005-process-abi-ipc.md)).
- **Devices.** PCIe, and device memory protection through the IOMMU ([ADR-0007](adr/ADR-0007-iommu.md)). The first device code (virtio, NVMe and a network path held to QEMU's own network) is in the kernel for now. Device standards reach programs through the SDK ([ADR-0015](adr/ADR-0015-device-standards-sdk.md)).
- **Storage.** The native filesystem's on-disk format ([ADR-0006](adr/ADR-0006-intuencefs.md)).
- **Security.** One random-number generator for the whole kernel ([ADR-0016](adr/ADR-0016-kernel-random-numbers.md)), and speculation and processor hardening ([ADR-0017](adr/ADR-0017-speculation-processor-hardening.md)). The threat model is in [`engineering/THREAT_MODEL_SYSTEM.md`](engineering/THREAT_MODEL_SYSTEM.md).
- **Input.** Typed input from the keyboard ([ADR-0022](adr/ADR-0022-typed-input.md)), being built.
- **Console.** An early console that does not need the classic serial port ([ADR-0010](adr/ADR-0010-early-console.md)).

## Files and trust

- **One container for every native file.** Executables (`.program`), shared libraries (`.shlib`), applications (`.sealedapp`), installers (`.installer`), drivers (`.drvpkg`), the kernel image, the release manifest and debug symbols are all profiles of the native binary format, VNBF ([ADR-0001](adr/ADR-0001-vnbf.md), [the specification](spec/VNBF.md)).
- **Two signatures on everything trusted.** Each signed file carries an Ed25519 and an ML-DSA signature, and both must verify. Root, kernel and release keys are the stronger ML-DSA-87 ([ADR-0001](adr/ADR-0001-vnbf.md)). The verification code is in [`security/crypto/`](../security/crypto) and [`runtime/vnbf/`](../runtime/vnbf).
- **No code runs at install time.** Installation is declarative.

## The rules around the code

- **Hardware scope:** [ADR-0009](adr/ADR-0009-hardware-targets.md).
- **What a failed boot check means on a real machine:** [ADR-0013](adr/ADR-0013-boot-proof-policy.md).
- **When a cost in speed is accepted:** [ADR-0018](adr/ADR-0018-performance-cost-policy.md).
- **The Server edition:** [ADR-0014](adr/ADR-0014-server-edition.md).
- **How the work is done:** the directive, [`CLAUDE.md`](../CLAUDE.md).

## Starting up, in order

1. The firmware starts the boot loader.
2. The loader checks the kernel image's signatures, loads it, and leaves the firmware's boot services.
3. The kernel sets up its memory, interrupts and clock.
4. It reads ACPI's tables and starts the other processors.
5. It starts its first programs in user mode.
6. In a test build, it then runs its own checks and reports each result on the serial console and on the screen.
