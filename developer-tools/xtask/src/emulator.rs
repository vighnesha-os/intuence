//! The boot tests' QEMU machine, as a list of arguments (TASKS item 253).
//!
//! [`description`] is the whole of it. `qemu_command` puts this build's files in their places,
//! and the package's machine is described with the same types (`alpha_package::emulator`).

use alpha_package::emulator::{Argument, Place};

use crate::settings::NetworkCard;
use crate::{Machine, QEMU_NVME_PAIRS, RTC_BASE, Settings};

/// Which processors share each cache, pinned on every machine (TASKS item 97; the coordinating
/// session's ruling Q4 (b)): L1 data and instructions and L2 per core, L3 per package. The
/// scheduling-domains proof's expected tree then follows from `cargo xtask`'s own options, under
/// QEMU's software processor and KVM alike, wherever the guest reports its caches at all (leaf 04H
/// on an Intel guest, Fn8000_001D on an AMD guest with TopologyExtensions, which TCG does not
/// emulate). QEMU 11.1.3 accepted it on every machine of `boot-matrix` (checked 2026-11-21).
const SMP_CACHE: &str = "smp-cache.0.cache=l1d,smp-cache.0.topology=core,smp-cache.1.cache=l1i,smp-cache.1.topology=core,smp-cache.2.cache=l2,smp-cache.2.topology=core,smp-cache.3.cache=l3,smp-cache.3.topology=socket";

/// The QEMU arguments of the `boot-acpi` machine beyond the usual ones (TASKS item 62; ADR-0019
/// A7): `nvdimm=on,hmat=on` go in through `INTUENCE_QEMU_MACHINE`; here, an NVDIMM in node 1 (the
/// NFIT), a third node with no memory and no processor holding the NVMe controller as a generic
/// initiator (SRAT type 5), every distance to it, and latencies, bandwidths and a memory-side
/// cache for every processor's node and every node with memory (the HMAT). It adds no PCI
/// function, so the usual proofs' counts hold. Checked against QEMU 11.1.3 with the guest paused
/// before it was booted: QEMU refuses an `hmat-lb` initiator with no processor, and an
/// `initiator` property naming the generic initiator's own node.
fn acpi_machine_args(cpus: u32) -> Vec<String> {
    let mut args: Vec<String> = [
        "-object",
        "memory-backend-ram,id=onvdimm,size=128M",
        "-device",
        "nvdimm,id=onvdimm0,memdev=onvdimm,node=1",
        "-numa",
        "node,nodeid=2",
        "-numa",
        "dist,src=0,dst=2,val=31",
        "-numa",
        "dist,src=1,dst=2,val=31",
        "-object",
        "acpi-generic-initiator,id=ogi0,pci-dev=onvme,node=2",
    ]
    .iter()
    .map(|a| (*a).to_string())
    .collect();
    // The HMAT's initiators are the nodes with a processor (QEMU refuses one without).
    let initiators: &[u32] = if cpus >= 2 { &[0, 1] } else { &[0] };
    for &initiator in initiators {
        for target in [0u32, 1] {
            let near = initiator == target;
            let (latency, bandwidth) = if near { (10, "10G") } else { (20, "5G") };
            args.push("-numa".into());
            args.push(format!(
                "hmat-lb,initiator={initiator},target={target},hierarchy=memory,data-type=access-latency,latency={latency}"
            ));
            args.push("-numa".into());
            args.push(format!(
                "hmat-lb,initiator={initiator},target={target},hierarchy=memory,data-type=access-bandwidth,bandwidth={bandwidth}"
            ));
        }
    }
    args.push("-numa".into());
    args.push(
        "hmat-cache,node-id=0,size=8M,level=1,associativity=direct,policy=write-back,line=64"
            .into(),
    );
    args
}

/// A `-numa node` value for node `id` with its 256M backend. On the ACPI machine the node also
/// names its processor, if it has one, and the initiator nearest its memory, which the HMAT
/// needs: QEMU spreads processors over the nodes itself only after it has read the HMAT's
/// options, which refuse an initiator with no processor yet.
fn numa_node(id: u32, machine: &Machine, acpi: bool) -> String {
    let cpus = machine.cpus();
    let node = format!("node,nodeid={id},memdev=onuma{id}");
    if let Some(ranges) = machine.node_cpus
        && let Some(range) = ranges.get(id as usize)
    {
        return format!("{node},cpus={range}");
    }
    if !acpi {
        return node;
    }
    if id < cpus {
        format!("{node},cpus={id},initiator={id}")
    } else {
        format!("{node},initiator=0")
    }
}

/// The machine every boot uses: q35 (the only machine type the Secure Boot firmware
/// supports), x86-64 with every feature TCG can emulate, and no network or display.
///
/// `machine` is what `crate::machine` makes of the same `settings`.
pub(crate) fn description(settings: &Settings, machine: &Machine) -> Vec<Argument> {
    let mut args = Arguments::default();
    args.option(
        "-machine",
        settings.machine_options(&format!("{},{SMP_CACHE}", settings.accel.machine())),
    );
    args.option("-cpu", settings.cpu.clone());
    // The ACPI machine's NVDIMM sits in a slot above the RAM. The RAM is 512 MiB unless
    // `boot-large` or `boot-rented` sets more (TASKS item 83).
    args.option(
        "-m",
        if settings.acpi {
            format!(
                "{},slots=2,maxmem={}M",
                settings.memory.qemu(),
                settings.memory.mib() + 512
            )
        } else {
            settings.memory.qemu()
        },
    );
    args.option("-smp", machine.smp.clone());
    for cpu in &machine.devices {
        args.option("-device", cpu.clone());
    }
    if machine.pptt.is_some() {
        args.path("-acpitable", "file=", Place::ProcessorTable);
    }
    // Two NUMA nodes so the ACPI SRAT is populated (CLAUDE.md §24, §28). The two halves'
    // backends sum to -m, and QEMU auto-distributes the vCPUs across the nodes, so this
    // is valid for any -smp (verified at 1/2/4/8, and for the sparse x2APIC machine,
    // whose packages go to one node each).
    for node in ["onuma0", "onuma1"] {
        args.option(
            "-object",
            format!(
                "memory-backend-ram,id={node},size={}",
                settings.memory.node()
            ),
        );
    }
    // With the ACPI machine's HMAT, each node names the initiator nearest its memory.
    args.option("-numa", numa_node(0, machine, settings.acpi));
    args.option("-numa", numa_node(1, machine, settings.acpi));
    // A cross-node distance so the ACPI SLIT is populated too (QEMU mirrors 1->0).
    args.option("-numa", "dist,src=0,dst=1,val=21");
    args.path(
        "-drive",
        "if=pflash,format=raw,readonly=on,file=",
        Place::FirmwareCode,
    );
    args.path(
        "-drive",
        "if=pflash,format=raw,file=",
        Place::FirmwareVariables,
    );
    args.path("-drive", "format=raw,file=fat:rw:", Place::BootPartition);
    // The IOMMU (CLAUDE.md §32, §58; ADR-0007), before the PCI devices it translates.
    args.texts(settings.iommu.device_args());
    // The NVMe controller and its test disk (CLAUDE.md §33).
    args.path(
        "-drive",
        "if=none,id=nvme0,format=raw,file=",
        Place::TestDisk,
    );
    let mut nvme = "nvme,serial=TESTDISK0001,drive=nvme0".to_string();
    if settings.nvme_pairs != QEMU_NVME_PAIRS {
        nvme.push_str(&format!(",max_ioqpairs={}", settings.nvme_pairs));
    }
    if settings.acpi {
        // Named, so the ACPI machine's generic initiator can name it.
        nvme.push_str(",id=onvme");
    }
    args.option("-device", nvme);
    if settings.acpi {
        args.texts(acpi_machine_args(machine.cpus()));
    }
    // A PCIe root port for the NIC (threat T4): clearing bus mastering stops its forwarding too,
    // and the driver must open it again above the device it attached (`boot-bridge`).
    let nic_bus = if settings.bridge {
        args.option(
            "-device",
            "pcie-root-port,id=rp0,chassis=1,slot=1,bus=pcie.0,addr=04.0",
        );
        ",bus=rp0"
    } else {
        ""
    };
    // A modern virtio-net NIC with a fixed MAC, on QEMU user networking (CLAUDE.md §54).
    // Its built-in TFTP server serves framekernel/assets read-only, so the kernel can
    // fetch its own initramfs image over the network and compare it with the embedded
    // copy (no host network involved). `iommu_platform=on` puts its DMA behind the IOMMU
    // (without it QEMU's virtio devices bypass it) and offers VIRTIO_F_ACCESS_PLATFORM.
    // `boot-other-network` moves it to 192.0.2.0/24 (TASKS item 288, R5 (a)): the card's proof
    // then sends nothing after the DHCP exchange and is not checked.
    let netdev = if settings.other_network {
        "user,id=net0,net=192.0.2.0/24,tftp="
    } else {
        "user,id=net0,tftp="
    };
    // `boot-other-card` gives the machine no card, or Intel's e1000, which the kernel has no
    // driver for (TASKS item 261). Without `-nic none` QEMU's q35 adds a card of its own, an
    // e1000e, at the NVMe controller's slot.
    match settings.network_card {
        NetworkCard::Virtio => {
            args.path("-netdev", netdev, Place::NetworkFiles);
            args.option(
                "-device",
                format!(
                    "virtio-net-pci,netdev=net0,mac=52:54:00:aa:bb:cc,disable-legacy=on,iommu_platform=on{nic_bus}"
                ),
            );
        }
        NetworkCard::Absent => args.option("-nic", "none"),
        NetworkCard::E1000 => {
            args.option("-netdev", "user,id=net0");
            args.option("-device", format!("e1000,netdev=net0{nic_bus}"));
        }
    }
    args.option("-display", "none");
    args.texts(["-no-reboot".to_string()]);
    args.option("-rtc", format!("base={RTC_BASE}"));
    args.0
}

/// The arguments collected so far, in QEMU's order.
#[derive(Default)]
struct Arguments(Vec<Argument>);

impl Arguments {
    /// An option and its value.
    fn option(&mut self, name: &str, value: impl Into<Argument>) {
        self.0.push(name.into());
        self.0.push(value.into());
    }

    /// An option whose value ends with a file or folder.
    fn path(&mut self, name: &str, before: &'static str, place: Place) {
        self.option(name, Argument::Path { before, place });
    }

    /// Arguments as they are.
    fn texts(&mut self, texts: impl IntoIterator<Item = String>) {
        self.0.extend(texts.into_iter().map(Argument::from));
    }
}
