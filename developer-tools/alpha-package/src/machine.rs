//! The package's machine: the one QEMU machine that the start scripts make (TASKS item 253, P3).
//!
//! It is the boot tests' plain machine with what a tester's computer asks for:
//! - **No option newer than it needs.** The boot tests pin the processors' shared caches with an
//!   option that older QEMUs lack; this machine does without.
//! - **The boot partition is read only.** It is the package's own folder, which QEMU shows as a
//!   disk, so nothing the machine does can change the package. QEMU's SATA disks cannot be read
//!   only, and its virtio disks can.
//! - **Nothing it was not told of:** no default devices, and none of the person's own QEMU
//!   configuration.
//! - **No keyboard, and a tablet that the system never reads.** A tablet says where on the screen it
//!   is, so QEMU need not take the mouse pointer to know how far it moved (QEMU's manual, "USB
//!   emulation", on `usb-tablet`). Without any pointing device a click in the window takes the
//!   pointer, as the owner met on 2026-12-04. This one is a single PCI function; a USB tablet would
//!   bring a USB controller too. QEMU uses it without any driver of the system's: it was QEMU's
//!   current mouse, and an absolute one, from the firmware to the last page.
//! - **No way out.** The network card is on QEMU's own network, which answers it and passes
//!   nothing on, and no port of the host's is open.

use crate::emulator::{Argument, Place};

/// What runs the machine's instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Processor {
    /// QEMU's software processor, which works on every computer and is the slower one.
    Software,
    /// The computer's own processor, through Linux's KVM.
    Kvm,
}

/// The options that differ between the two processors.
#[must_use]
pub fn processor(processor: Processor) -> Vec<Argument> {
    let (machine, cpu) = match processor {
        Processor::Software => ("q35,i8042=off", "max"),
        // Interrupt remapping needs the I/O APIC in QEMU, and not in the host's kernel.
        Processor::Kvm => ("q35,i8042=off,accel=kvm,kernel-irqchip=split", "host"),
    };
    ["-machine", machine, "-cpu", cpu]
        .map(Argument::from)
        .to_vec()
}

/// The MiB of memory the machine is given, in two nodes of half each. The start files say it to a start that had too
/// little for the system's checks (TASKS item 264).
pub const MEMORY_MIB: u32 = 512;

/// The options that both have, for a window called `title`. What the window is, and where the
/// serial port's output goes, are the caller's.
#[must_use]
pub fn rest(title: &str) -> Vec<Argument> {
    use Place::{BootPartition, FirmwareCode, FirmwareVariables, NetworkFiles, TestDisk};
    let mut arguments: Vec<Argument> = ["-nodefaults", "-no-user-config", "-no-reboot"]
        .map(Argument::from)
        .to_vec();
    let mut option = |name: &str, value: Argument| arguments.extend([name.into(), value]);
    let path = |before, place| Argument::Path { before, place };
    option("-name", title.into());
    option("-m", format!("{MEMORY_MIB}M").into());
    option("-smp", "2".into());
    // Two nodes of memory, as the boot tests' machines have.
    for node in ["onuma0", "onuma1"] {
        let memory = format!("memory-backend-ram,id={node},size={}M", MEMORY_MIB / 2);
        option("-object", memory.into());
    }
    option("-numa", "node,nodeid=0,memdev=onuma0".into());
    option("-numa", "node,nodeid=1,memdev=onuma1".into());
    option("-numa", "dist,src=0,dst=1,val=21".into());
    let code = "if=pflash,format=raw,readonly=on,file=";
    option("-drive", path(code, FirmwareCode));
    let variables = "if=pflash,format=raw,file=";
    option("-drive", path(variables, FirmwareVariables));
    // Before the devices it translates, as in the boot tests' machines.
    option("-device", "intel-iommu,intremap=on,eim=on".into());
    let disk = "if=none,id=nvme0,format=raw,file=";
    option("-drive", path(disk, TestDisk));
    option("-device", "nvme,serial=TESTDISK0001,drive=nvme0".into());
    let network = "user,id=net0,restrict=on,tftp=";
    option("-netdev", path(network, NetworkFiles));
    let card =
        "virtio-net-pci,netdev=net0,mac=52:54:00:aa:bb:cc,disable-legacy=on,iommu_platform=on";
    option("-device", card.into());
    let boot = "if=none,id=boot,format=raw,readonly=on,file=fat:";
    option("-drive", path(boot, BootPartition));
    let boot = "virtio-blk-pci,drive=boot,disable-legacy=on,bootindex=0";
    option("-device", boot.into());
    option("-vga", "std".into());
    option("-device", "virtio-tablet-pci,disable-legacy=on".into());
    arguments
}

/// Everything QEMU is given for the machine itself.
#[must_use]
pub fn arguments(title: &str, which: Processor) -> Vec<Argument> {
    let mut arguments = processor(which);
    arguments.extend(rest(title));
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is wrong with `arguments` for the person who runs them (the contract's §4): the only
    /// files are the package's, the firmware's code and the copies in its own folder; the boot
    /// partition is the one host folder that is a disk, and is read only; and the network card is
    /// on a network that ends in QEMU.
    fn unsafe_for_the_host(arguments: &[Argument]) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut boot_partitions = 0;
        for argument in arguments {
            match argument {
                Argument::Text(text) => {
                    let files = ["file=", "fat:", "/", "\\", "path=", "tftp="];
                    let network = ["user,", "tap,", "bridge,", "socket,", "fwd=", "vnc"];
                    let others = ["-nic", "-net", "-redir", "-gdb", "-s", "-qmp", "-chardev"];
                    let held = |part: &&&str| text.contains(**part);
                    wrong.extend(files.iter().find(held).map(|p| format!("{text}: {p}")));
                    wrong.extend(network.iter().find(held).map(|p| format!("{text}: {p}")));
                    if others.contains(&text.as_str()) || text.starts_with("snapshot") {
                        wrong.push(text.clone());
                    }
                }
                Argument::Path { before, place } => {
                    let needed: &[&str] = match place {
                        Place::BootPartition => {
                            boot_partitions += 1;
                            &["format=raw,readonly=on,file=fat:"]
                        }
                        Place::FirmwareCode => &["if=pflash,format=raw,readonly=on,file="],
                        Place::FirmwareVariables => &["if=pflash,format=raw,file="],
                        Place::TestDisk => &["if=none,id=nvme0,format=raw,file="],
                        Place::NetworkFiles => &["user,id=net0,restrict=on,tftp="],
                        Place::ProcessorTable => &["nothing: the package has no such file"],
                    };
                    let as_needed = needed.iter().all(|part| before.ends_with(part));
                    if !as_needed || before.contains("fwd=") || before.contains("snapshot") {
                        wrong.push(format!("{before}{place:?}"));
                    }
                }
            }
        }
        if boot_partitions != 1 {
            wrong.push(format!("{boot_partitions} host folders as disks"));
        }
        wrong
    }

    #[test]
    fn the_machine_reaches_nothing_of_the_host_but_its_own_files() {
        for which in [Processor::Software, Processor::Kvm] {
            assert_eq!(
                unsafe_for_the_host(&arguments("The System", which)),
                [""; 0]
            );
        }
    }

    #[test]
    fn a_machine_that_reaches_more_is_refused() {
        let path = |before, place| Argument::Path { before, place };
        let planted: [(&str, Argument); 11] = [
            ("a disk of the host", "file=/dev/disk0".into()),
            ("a host folder", "file=fat:rw:boot".into()),
            ("another folder of the host", "format=raw,file=C:\\".into()),
            ("a port of the host", "user,hostfwd=tcp::22-:22".into()),
            ("a bridge to its network", "tap,id=net1".into()),
            ("a screen on a port", "vnc=:0".into()),
            ("a debugger's port", "-s".into()),
            (
                "the boot partition to write to",
                path("format=raw,file=fat:rw:", Place::BootPartition),
            ),
            (
                "a second one",
                path(
                    "if=none,id=boot,format=raw,readonly=on,file=fat:",
                    Place::BootPartition,
                ),
            ),
            (
                "a network that goes on",
                path("user,id=net0,tftp=", Place::NetworkFiles),
            ),
            (
                "a file in the system's own temporary folder",
                path("if=none,snapshot=on,format=raw,file=", Place::TestDisk),
            ),
        ];
        for (what, argument) in planted {
            let mut arguments = arguments("The System", Processor::Software);
            arguments.push(argument);
            assert!(!unsafe_for_the_host(&arguments).is_empty(), "{what}");
        }
    }

    #[test]
    fn the_processors_differ_in_two_options_alone() {
        let [software, kvm] = [Processor::Software, Processor::Kvm].map(processor);
        assert_eq!(software.len(), kvm.len());
        let options = |of: &[Argument]| of.iter().step_by(2).cloned().collect::<Vec<_>>();
        assert_eq!(options(&software), options(&kvm));
        assert_eq!(options(&kvm), ["-machine".into(), "-cpu".into()]);
    }
}
