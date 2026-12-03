# QA: a build tested as a user meets it

| | |
|---|---|
| What | TASKS item 258, part 1: the test list, what VirtualBox needs, and where it can run. Documents only: **no test here has been run, and no package exists yet** |
| Written | 2026-12-03, by lane D, an AI session. No person has reviewed it |
| Held by | Lane D. The package and its screens are lane B's (TASKS items 253 and 255). The two example programs are lane D's own (item 256), so lane D is not independent on them: the Founder session's start covers them too |
| Open | The words on the screens, which the HCI Architect writes (item 259). Tests that need them say **open** |

## How a package passes

1. **The pass names one file by its SHA-256.** A changed file is a new file, and the whole list is run again.
2. **The result is written,** in `docs/engineering/`, one file for each package tested. It gives the file's SHA-256; each system with its version, its processor and its QEMU version; each test as **pass**, **fail** or **not run**, with what was seen; and who ran it.
3. **"Not run" is never a pass.** The package passes only when every test of this list passes on macOS, Linux and Windows. A test that cannot run on one system says why, and the pass says so in its first lines. Whether that is enough is the Founder session's decision, not QA's.
4. **A failure goes to the package's owner** with the file's SHA-256, the system, the steps, what was seen and the log. QA does not repair what it tests.
5. **The tester has the tester's page and nothing else:** no source tree, no Rust, no help from this project's notes. Where the page does not say what to do, that is a failure of the page.

## The test list

Each test says what is done, what must be seen, and what counts as a failure. Each runs on all three systems unless it says otherwise.

### A. The file

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| A1 | Work out the file's SHA-256 with the system's own tool, as the page says | The value the page gives | Another value, or a step that does not work as written |
| A2 | Unpack it with what the system brings | One folder, with one thing in it that is plainly the one to start | Files scattered beside it, a tool the page does not name, or a warning from the system that the page does not explain |
| A3 | Read every file's name and look into each text file | The release identity; our licences; every other notice the package owes; checksums that match | A missing notice; a checksum that does not match; a private key; a person's name, user name, home folder or computer name |
| A4 | Build the package twice from its commit, on Linux and on macOS | The same SHA-256 both times, and the file under test | Any difference |
| A5 | Unpack it into a folder whose name has a space and letters of another script (Telugu), and start it there | It starts as in B1 | It does not start, or it writes somewhere else |

### B. The start

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| B1 | On a system with QEMU installed as the page says, follow the page from its first line | One command or one double-click starts it. A window opens and the first page is in it | More steps than the page gives, an error, or no window |
| B2 | Start it on a system without QEMU | One plain message: what is missing, and where to get it. Nothing else happens | A message from the shell alone, a window that closes at once, or silence |
| B3 | Start it with the oldest QEMU the page allows, and with today's newest | As B1, both times | It fails, or the page names no oldest version |
| B4 | Start it as an ordinary user | No request for an administrator's password, and no question from the firewall | Either of them |
| B5 | Change one byte in each file that starts, one at a time, and start it | It stops and says in words that the file is damaged | It starts as if nothing had happened, or stops with nothing said |
| B6 | Start it twice at once | Both run, or the second says plainly that it cannot | One damages the other's log or disk, or one hangs |
| B7 | Start it with the computer's network turned off | As B1. A result that needs the network says so | It hangs, or it reports a fault in itself |

### C. How long it takes

Times are taken with a clock, from the command or double-click, three runs on each system. The slowest counts, and all are recorded. **A time on QEMU's software processor says nothing about a real one.**

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| C1 | Time until something from us is on the screen | The time, recorded. A limit is **open** (item 259) | Over the limit, once there is one |
| C2 | Time the longest stretch in which nothing on the screen changes, before the last page | The time, recorded. A limit is **open** (item 259) | Over the limit, once there is one |
| C3 | Time until the last page | At most 120 s, which is `boot-test`'s own limit for a boot. **Provisional:** no slow PC has been measured | Over the limit |
| C4 | From opening the tester's page to the last page, for someone who has QEMU | Under ten minutes (`docs/ALPHA_PLAN.md`) | Over it |

### D. What is on the screen

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| D1 | Read the first page | The limits, in item 259's words. **Open** | **Open** |
| D2 | Watch while it starts | Short, calm progress in item 259's words, and no line of the log. **Open** | A line of the log, or the same words while nothing goes on |
| D3 | Read the last page | What ran, what failed and why, the storage and network results, and where the log is (item 255). **Open** for the words | One of these is missing |
| D4 | Hold every statement on the last page against the log of the same run | Each has its line in the log, with the same result and the same counts | A statement that the log does not bear out, or a failed check in the log that the page leaves out |
| D5 | Look for the two example programs' results in the log, and on the page if item 259 puts them there | "isolation: result: works…" and "messages: result: works…", each whole and once | A result missing, broken or twice. *(Lane D's own programs)* |
| D6 | Leave the last page for ten minutes | It is still there, unchanged | It goes away, or the window closes |
| D7 | Read every page at the window's first size, and after making the window larger and smaller | Every word can be read, and none is cut off | A cut or unreadable word |
| D8 | Click into the window and come out again | The page says how to get the pointer and the keyboard back, and it works | The pointer stays caught, and the page does not say how to free it |

### E. When something fails

The faults below need no changed file. Each is made with the command's own options, where the package lets a tester set them, or by running the package's QEMU command with one thing changed. A fault that can be shown only with a changed kernel is tried on a file of its own, built for that, named by its own SHA-256 and never given to anyone.

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| E1 | Take the test disk away | It goes on. The last page says that storage was not tested, and why | It says that storage works, or stops |
| E2 | Take the network card away | The same for the network | It says that the network works, or stops |
| E3 | Give it a processor below what it needs | It stops before the kernel runs, and says what the processor lacks | A black screen, or a restart in a circle |
| E4 | Give it a processor without SMAP | The kernel refuses to start and says so on the screen (ADR-0013) | The calm progress stays on the screen as if it went on |
| E5 | Give it too little memory | It stops and says so | A black screen, or a hang |
| E6 | In a file built for it: let one check fail that does not stop the start | The last page names it in plain words, and says that the rest went on | It is not on the last page |
| E7 | In a file built for it: let the kernel panic while it starts, and while the last page is up | The panic takes the screen, and the log has every line of it (item 255) | It is hidden behind a page |
| E8 | Open the log where the page says it is | Plain text, complete from the first line to the last, with the release identity in it | It is elsewhere, cut off, or without the identity |
| E9 | Look for the person in the log | No user name, home folder, computer name, real network address or serial number of real hardware | Any of them |
| E10 | Report a fault as the page says, up to the last step, and do not send it | The page asks for what is needed to find the fault, and the steps work | A step that does not work, or a question a tester cannot answer |

### F. The end

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| F1 | Close the window at the last page, as the page says | It ends at once, and no QEMU of ours is left running | Something stays, or the page does not say how to end it |
| F2 | Close the window while it starts. Then again with the terminal's own way to stop | The same, and the log is readable up to there | Something stays, or the log is empty |
| F3 | Compare the user's folders from before the start and after the end | Nothing of ours outside the package's folder. What QEMU itself writes is named in the result | A file of ours elsewhere |
| F4 | Let the computer sleep while it runs, and wake it | It goes on, or ends and says why | It hangs, or says that all is well after a wrong time |

### G. A second start

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| G1 | Start it again at once | The same pages and the same results | A result that differs from the first time |
| G2 | Look for the first run's log | It is where the page says, or the page says that each start writes a new one | It was lost, and nothing said so |
| G3 | Start it after F2 | As G1 | A result spoilt by the broken-off run |
| G4 | Move the folder and start it. Then delete the folder | It starts. After that nothing of it is left | It does not start, or something is left |

### H. Safe for the person who runs it

| # | Done | Must be seen | A failure is |
|---|---|---|---|
| H1 | List the ports the computer listens on before the start and while it runs | No new one | A port of QEMU's or ours |
| H2 | Read the whole command line that QEMU was started with | No disk, USB device or folder of the person's own, apart from the package's folder | Any of them |
| H3 | Watch what the computer sends to the network while it runs | Nothing on account of the package. If there is something, the page names it | Something the page does not name |

## A second virtual machine program: VirtualBox

Another program has other firmware and other devices, so it finds other faults. This part is read from Oracle's manual and the project's own change log alone. VirtualBox's source was not read and will not be (CLAUDE.md §3).

**Read on 2026-12-03:** VirtualBox 7.2.22, the newest (released 2026-10-20). Sources: the [user guide for 7.2](https://docs.oracle.com/en/virtualization/virtualbox/7.2/user/index.html), the sections named in the table and the `VBoxManage` reference, and the [change logs for 7.0 to 7.2](https://www.virtualbox.org/wiki/Changelog-7.2).

### What it gives, what we need, and what would fail

"As it comes" is a new virtual machine with nothing changed. **Every entry in the last column is a prediction from documents. Nothing has been tried.**

| Part | What ORIGINS needs | What VirtualBox gives | What I expect |
|---|---|---|---|
| **The computer** | x86-64 | On a PC, x86 and x86-64 guests. On an Arm computer, Arm guests only ("Host and Guest Combinations", "Arm Host Limitations") | Never on the owner's Mac |
| **Firmware** | UEFI, 64-bit | BIOS as it comes. UEFI is a setting ("Alternative Firmware (UEFI)"; `--firmware=efi64`) | **As it comes, nothing starts.** With the setting, the loader should start |
| **The disk file** | A disk that holds the loader where UEFI looks for it | Its own disk formats. It turns a raw image into one of them (`VBoxManage convertfromraw`). The manual names no way to show a folder as a disk, which is how our own QEMU runs do it | **The package needs a raw disk image,** or a virtual machine file made from it. For lane B (item 253) |
| **Chipset** | PCI Express with its table (MCFG) | PIIX3 as it comes, without PCI Express. ICH9 is a setting, and has it and MSI ("Motherboard Tab"; `--chipset=ich9`) | **As it comes, no device driver binds:** the kernel reports PCIe as failed and goes on without drivers (ADR-0013). ICH9 is needed |
| **Processor** | `x86-64-v3`, with AVX and AVX2; SMEP and SMAP | The host's own features as it comes (`--cpu-profile=host`). The manual does not list them. The change log says that 7.2 gives `x86-64-v3` where Windows's own Hyper-V is underneath, so older versions there did not | **Not known.** Without one of them the start is refused, with words. Of all rows this is the one to try first |
| **Local APIC** | x2APIC: without it the kernel refuses to start | On as it comes (`--x86-x2apic`) | Should work |
| **I/O APIC** | One, for more than one processor | A setting, and needed for more than one processor ("Motherboard Tab") | Set it on |
| **Processors** | 1 or more. Several checks need 2 | Up to 32 | Two, as our QEMU runs have |
| **Clocks** | One of the 8254 timer, the ACPI timer or the processor's own report, to measure the rate. An HPET is optional | The HPET is off as it comes (`--x86-hpet`). The manual does not name the other two | Should work. How exact the rate is under its own clock handling is not known |
| **IOMMU** | None, or a working Intel VT-d or AMD-Vi | None as it comes. Both kinds are a setting, with ICH9 only (`--iommu`) | With none, devices reach memory directly and the drivers still bind (ADR-0007). **With one, the other program's VT-d and AMD-Vi is the best new test of that code** |
| **Storage** | An NVMe controller | NVMe is one of its controllers, and part of the free base package since 7.2. Starting from it needs UEFI ("Virtual Storage") | The driver should bind. It writes only to a disk with our own mark (owner item 384), so the writing checks need the disk image to carry it |
| **Network card** | virtio-net with the modern interface and MSI-X | AMD's PCNet as it comes. virtio is a setting (`--nic-type=virtio`). The manual does not say which interface it has, or whether it has MSI-X | **As it comes, the kernel says that the card is not virtio and tests no network.** With virtio: not known |
| **The network behind it** | Our check asks for an address by DHCP, pings 10.0.2.2, and fetches one file from it by TFTP, which our QEMU command puts there | The same addresses, with its own TFTP server at 10.0.2.4 and not at 10.0.2.2 ("Virtual Networking") | **The TFTP part fails**, as nothing puts the file there. The last page must not call that a fault of the system (item 255) |
| **Screen** | A UEFI screen of 8 bits for each colour | UEFI's screen, at 1024 by 768 and 32 bits as it comes | Should work |
| **The log** | A serial port, for the file | Up to four, all off as they come. One can write to a file (`--uart1`, `--uart-mode1=file`) | Needs a setting. Without it there is no log file |
| **Power off** | Nothing today: the kernel stops and the window stays | A button that asks the guest to shut down, and one that turns it off | The first does nothing. The page must name the second |

**What that means for the package:** VirtualBox needs its own virtual machine file with at least these settings: UEFI, ICH9, I/O APIC, two processors, NVMe, virtio, and a serial port to a file. A tester should not have to set them by hand. Whether the alpha carries one is the Founder session's question. My recommendation is **no, not in the first package:** first we try it ourselves, since the processor row and the network row may each stop it.

### Where it can run without spending

| Place | What speaks for it | What speaks against it |
|---|---|---|
| **The owner's Mac** | It is here | It cannot: Arm (above) |
| **GitHub's Linux runner** (`ubuntu-24.04`) | Free and unlimited for a public repository. It has hardware virtualization: our CI starts the kernel there through KVM today. VirtualBox supports its kernel series (7.0). By its change log it shares Intel's VT-x with KVM on kernels from 6.16 on | VirtualBox is not on the image (read today, image 20261122.23.1), so it would be **installed at each run**, with a kernel module built for the runner's kernel. Nobody looks at a screen there: a picture can be taken. The change log says nothing of the same sharing on AMD processors, which these runners often have. GitHub's page does not promise nested virtualization, so it can stop working |
| **GitHub's Windows runner** (`windows-2025`) | Free. A second host system | VirtualBox is not on the image (20261124.341.2). It is itself a Hyper-V guest, and the manual says to turn Hyper-V off when using VirtualBox. Least likely to work |
| **GitHub's Intel Macs** (`macos-15-intel`, `macos-26-intel`) | Free. macOS on an Intel processor is a supported host | Not on the image (20260824.0482.1). GitHub's page says that nested virtualization is not supported, in its part on the Arm Macs; whether the Intel ones have it is not stated |
| **A PC with Windows or Linux** | What a tester has. A person sees the screen. No second layer of virtualization | We have none. The friend's PC is a bench machine (owner items 381 to 383) with rules of its own, and each use needs the owner's word |

**Recommendation:** GitHub's Linux runner first, by hand on a branch of its own and never as a required check. It answers the rows marked "not known". A PC follows before anyone outside is told that VirtualBox works. **Both need the owner's word first,** since VirtualBox is installed: its base package is free software under the GPL, version 3, and the extension pack, which has its own licence, is not needed for anything above.

**Until one of them has run, every text of ours says: "started in QEMU; VirtualBox not tried".**

## Where the list itself runs

| System | Where | What it cannot show |
|---|---|---|
| **macOS** | The development Mac, with a window on its screen | An Intel Mac. The processor is emulated, so times are long |
| **Linux** | GitHub's runner, through the launcher as item 253's CI does, with pictures of the window | What a person notices: whether a window comes to the front, how it feels |
| **Windows** | GitHub's runner, the same | The same, and the questions Windows asks about a file from the internet (A2, B4), which a runner may not ask |

- **The file on the runners:** item 253 says that nothing is published, a CI artifact included. So each runner has to build the file itself, and QA accepts it only if its SHA-256 is the tested file's. **Whether Windows can build it is open,** and it is a question for item 253's contract.
- **Three tests want a person at a real PC:** A2, B4 and D8 on Windows and on Linux. I will mark them "not run", with this reason, unless the owner names a PC.

## Questions, with a recommendation each

1. **For lane B (253): a raw disk image in the package,** instead of a folder that QEMU shows as a disk? **Recommendation: yes.** One image is the same on every system, its SHA-256 covers it, VirtualBox can take it later, and B5 can damage it in one place.
2. **For the HCI Architect (259): the two limits of C1 and C2,** and whether the two examples' results are on the last page. **Recommendation:** at most 10 s without a change on the screen, and both results on the page.
3. **For the owner, later, with the package:** VirtualBox on GitHub's Linux runner, and a PC for the three tests above. Nothing waits for it today.
