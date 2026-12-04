# Try the Arnava OS alpha: a guide for testers

**There is nothing to download yet,** and no date is set. When there is, this page will give the address and the file's checksum.

With QEMU already on your computer, the whole test should take less than ten minutes. If you need longer, please tell us, because then this page has a fault.

## What it is

A **development snapshot, build 0**, of a new operating system: an early test version, not a product. It starts in a window on your Mac or PC, checks itself, shows the result and stops.

**What you must know first:**

- **Use it only in a virtual machine.** It has never fully started elsewhere.
- **Never use it for real data.**
- **AI tools wrote almost all of it. No person has reviewed the code line by line.** The [statement of authorship](AUTHORSHIP.md) says more.
- **Its signature uses a test key that anyone can use.** To check your copy, compare the file's SHA-256 with the published one.

**What it does:** it starts its own kernel on two processors, runs small test programs, and shows that a program which breaks a memory rule is ended while the rest goes on. It writes to a small test disk of its own and fetches one small file over a network inside QEMU.

**What it cannot do yet:** take anything you type or click, run your programs, keep your files, reach the internet, or be installed. There is no desktop.

## What you need

- **A Mac, or a PC with 64-bit Linux,** with about 1 GB of free memory. **Windows comes with the next step:** there is no start file for it yet.
- **[QEMU](https://www.qemu.org/download/),** a free program that runs a computer inside yours, with its UEFI firmware. This version starts in QEMU only: in no other virtual machine program, and not on a computer itself.

To install QEMU on a Mac with [Homebrew](https://brew.sh):

```bash
brew install qemu
```

On Ubuntu:

```bash
sudo apt install qemu-system-x86 qemu-system-gui ovmf
```

Installing QEMU can ask for your administrator password. **The alpha itself never needs it,** and refuses to run with administrator rights.

## Start it

1. **Check the ZIP file.** Work out its SHA-256 and compare it with the published one. On a Mac, type `shasum -a 256` and a space in the Terminal app, drag the file into the window, and press Enter. On Linux, do the same with `sha256sum`. A different number means a damaged or different file: do not start it.
2. **Unpack the whole ZIP file.** It does not start from inside it.
3. **Start it:**
   - **On a Mac,** double-click `start.command`. If macOS will not open it, open the Terminal app, type `sh` and a space, drag the file `start.sh` into the window, and press Enter.
   - **On Linux,** open a terminal in the folder, type `sh start.sh` and press Enter.

If something is missing, the start file says what it is and does not start the system.

**It is tested with QEMU 11.1.3.** Another version may work, and the start file says which one it found.

## What you will see

1. **A few lines of text in the terminal window:** the limits above, your QEMU's version, and which processor is used. Leave that window open.
2. **A second window opens.** After some technical lines, it shows the first page: what this is, and how to leave. If the window is too small or too large, change its size, and the picture should follow.
3. **Six rows of dots grow under the text.** Each dot is a check that passed. An X is one that failed.
4. **A sunset over water fills the window for about 8 seconds.** It is a test picture, and nothing in it can be clicked.
5. **The last page is the result.** It stays until you close the window.

**How long it takes depends on your computer.** On the project's own Mac, with an Apple M1 Max, a start took about 35 seconds on 4 December 2026. No slow computer has been measured.

The technical lines and the full record still say Origin OS, the project's first name.

### Is a FAILED line normal?

**One is.** On a Mac, a normal start shows one X, in the row "Processors", and the last page has the line `FAILED: speculation controls`. On Linux it can show one or none.

Those controls keep one program from learning another's secrets by timing. QEMU's software processor, which every Mac uses here, has none of them, so the check always fails there. The full record calls such a result "degraded".

**Please report any other X.** There is one exception: on another network setup than the one the start file makes, the network check shows as failed, and that is expected for now. The last page then has these two rows:

```text
  FAILED: network card
  Network   FAILED. Arnava OS went on without it.
```

## Leave it, and remove it

- **To leave,** close its window. You can do that at any time. If you are asked whether to quit, say yes.
- **To remove it,** delete the folder and the ZIP file. It wrote nothing outside that folder.
- **QEMU stays until you remove it.** If you do not need it for anything else, use `brew uninstall qemu` on a Mac, or `sudo apt remove qemu-system-x86 qemu-system-gui ovmf` on Ubuntu.

**What it does on your computer:** it installs nothing, downloads nothing and sends nothing. The system in the window sees none of your disks, and its network ends inside QEMU.

## Report a fault

Please report it if:

- it did not start, or the dots stopped and never went on;
- you saw an X that is not explained above;
- a page was cut off or could not be read;
- a step on this page did not work, or you did not understand it.

**Keep the file `arnava-log.txt`.** It is in the folder you unpacked, and says how far the start came. The next start renames it to `arnava-log-before.txt`, and the one after that replaces it. So copy it before you try again.

**What is in it:** what the system said while it started, the date and time, and which processor it was given. On Linux that can be your computer's own: its maker, its model numbers and its speed. It should hold no name and no file of yours. Please look through it before you send it, because **a report is public.**

**Where:** the [bug report form](https://github.com/vighnesha-os/origins/issues/new?template=bug_report.yml) on GitHub, for which you need a free account. The form was made for programmers, so this is what to write:

| Field | What to write |
|---|---|
| What happened | What you saw, and what you expected. **Then drag `arnava-log.txt` into this field** |
| How to reproduce it | How you started it: the double-click, or the line you typed |
| Source revision | The long number after "commit" in the second line of `MANIFEST.txt` |
| Where it ran | "QEMU, software processor (TCG)" on a Mac. On Linux, the line "Processor:" in the terminal says which: KVM or software |
| Environment details | Your system and its version, and your QEMU's version, which the terminal shows. Leave out `rustc` |
| Output | If it did not start, the text in the terminal. It can name your folders, and so your user name: take that out first |

**A way to attack the system** does not belong in a public report. [`SECURITY.md`](../SECURITY.md) says how to send it privately.

The project has one maintainer. Each report is welcome, and no answer by a certain date is promised.

## What has been tried, as of 4 December 2026

| Where | What |
|---|---|
| A Mac with an Apple M1 Max, QEMU 11.1.3 | The project's automatic test unpacked the package and started it through its start file, without a window. It ended with the result described above |
| Linux | The start file is written. The package has not been started there yet |
| Windows | No start file yet |

**Not tried by a person yet:** the window, the double-click, and this page from its first line to its last. The project's own test comes first, and nobody outside is asked before it has passed.

An AI session wrote this page. No person has reviewed it yet.
