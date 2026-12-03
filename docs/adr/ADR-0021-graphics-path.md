# ADR-0021: The graphics path to the first pixels

| | |
|---|---|
| Status | **Accepted** on 2026-12-02 by the Founder session under item 440, as owner item 446: its six parts in substance with conditions on parts 1, 5 and 6, then this text, which states them, as it stood at commit `7f46334d` |
| Decides | Who holds the display; how a program in ring 3 reaches it; the pixel formats; whether the first program that draws is the compositor's first form; and where the renderer's code lives |
| Leaves | The compositor's design, its clients' interface (ADR-0011 T3) and its threat model (exit test M8-3), to M8; GPU acceleration, to M11; HDR and colour management (§52, "where supported") |
| Requires | CLAUDE.md §1 ("Deny by default"; no client reads memory another left behind), §7, §18, §48, §50 to §52, §58; ADR-0005 C7 and its Amendment 12 (the device object); ADR-0011 N1 and T3; ADR-0013; ADR-0018 V3 |
| Performance cost | Measured: an uncached framebuffer write, 105 to 245 ns a pixel under KVM on an AMD EPYC 7763 (`console.rs`); see "Cost" and ledger row CL65 |
| Code | None changed. Its build tasks: TASKS item 237 (U1, the renderer moved); U2 and U3 numbered after acceptance |
| Evidence | `docs/engineering/PATH_TO_FIRST_PROGRAM_AND_PIXELS_2026-12-01.md`, part (b); `framekernel/src/raster.rs`; `framekernel/src/console.rs`; `framekernel/paging/src/layout.rs`'s `framebuffer_mapping`; `framekernel/src/memory_object.rs` |

## Context

`main` has a 2D software rasterizer in the kernel (`raster.rs`: pure, no imports, no `unsafe`, host-tested, `0xAARRGGBB` with straight alpha over any surface addressed by a stride), whose scene a boot proof checks by CRC. The kernel's console draws on the firmware's framebuffer, mapped uncached, and can withdraw from it. A memory object (ADR-0005 C7) is frames from the allocator; nothing in ring 3 can reach device memory. There is no `ui/`, no compositor and no display capability. The critical path asks for the first pixels drawn in ring 3 by the UI's renderer under QEMU.

## Decisions

### G1. The kernel holds the display and lends it to one process at a time

The kernel keeps the framebuffer, as its console does. A process that holds a **display handle** (G2) maps the framebuffer as a **device object** (ADR-0005 Amendment 12). While a process holds the display, the console does not draw on the screen; serial goes on.

- **(a) Cleared before it is lent.** The kernel clears every byte the object covers before the handle is given, so a holder never reads the console's lines or a previous holder's frame (§1: no client reads memory another left behind). The device object is never zeroed when it is made, since it is the display's own memory; it is cleared at each hand-over.
- **(b) Taken back without the holder's help.** A panic draws on the screen whoever holds it, as the console draws today. The kernel can end a holder's mapping at any time (`UserSpace::unmap`, with its shootdown), and does so when the holder exits, closes its handle, or is ended; a hung holder therefore does not keep the screen. On the way back, the console clears the screen, takes it and says so on both outputs.
- **(c) One holder, by the kernel.** The mapping is read-write and never executable. The display handle carries `map` and no other right: it can be neither duplicated nor sent. The kernel lends the display to one process at a time, and only the handle of the present loan can map it. A handle to a loan that has ended stays until it is closed, and maps nothing. "One holder at a time" is a kernel invariant. (Corrected on 2026-12-03 by owner item 465: the text said that the kernel refuses a second display handle while one exists. One that is dead can.)
- **(d) Exactly the framebuffer reported.** The object covers the framebuffer the firmware reported and the loader checked, as `framebuffer_mapping` covers it: the visible bytes (stride times height times four) rounded out to whole pages at both ends. The bytes of those pages outside the visible bytes are lent only if they lie inside the framebuffer memory the firmware reported; then they are the display's own memory, cleared by (a), and the holder may see them. If the boot information cannot show that, the kernel refuses to lend a framebuffer whose base is not page-aligned or whose visible bytes are not a whole number of pages ("not supported"). U2 states which of the two the boot information allows.
- **(e) Cost.** See "Cost".

### G2. A program reaches the display only through `origin.core`, with a capability granted at its start

A call through `origin.core` (ADR-0011 N1) maps the device object behind the display handle; there is no private door (§48). The handle is given at a program's start, only to a program whose manifest declares the display capability, by a launcher that holds it (deny by default; the rule §48 sets for starting programs is the precedent). Until the compositor exists, the only granter is the boot proof (G4). A process without the capability is refused.

### G3. Two pixel formats, from the firmware's report

The device object reports width, height, stride and format. Two 32-bit layouts are supported: blue-green-red-reserved, which is the renderer's `0xXXRRGGBB` as it stands, and red-green-blue-reserved, which the writer swizzles. A bitmask format, or a display that offers only block transfers, is "not supported". The display ignores the alpha byte.

### G4. The first program that draws is a proof before the compositor, not its first form

The first-pixels program is a carried boot-proof program: the boot proof alone grants it the display; it draws one frame and ends, and the display returns (G1 (b)). The compositor's threat model therefore still comes before the compositor's design (exit test M8-3). The display capability is itself a privileged interface (§58), so this ADR states its threats now (see "Threats").

### G5. The renderer starts from `raster.rs`, moved to `ui/rendering/`, with no second copy

`raster.rs` moves into a crate at `ui/rendering/` (`origin-rendering`): `no_std`, no `alloc`, no `unsafe`, no dependencies. The kernel's rasterizer proof and the first-pixels program both depend on it, and the kernel keeps no copy (§7). It is a plain library with no SDK interface: the kernel's image may depend on it as on any of its library crates, under the image and dependency gates, which gain it as a permitted dependency; nothing under `ui/` depends on the kernel or on the SDK's private crates. The UI's renderer grows in this crate (§50); text waits for §51's engine.

### G6. What is the owner's

This ADR and ADR-0005 Amendment 12 are the owner's: they set a capability and an object kind (ABI). U2 and U3 are numbered only after acceptance; U1 is TASKS item 237, which lands after this text is accepted.

## Alternatives

| Alternative | For | Against |
|---|---|---|
| A kernel "present" call that copies a program's surface to the screen | No device memory in ring 3 | A compositing path in the kernel that the compositor later replaces: two paths for one job, and a copy per frame |
| The first program as the compositor's first form | One step fewer later | The compositor's threat model (M8-3) would have to come first, before any pixel |
| A new renderer written for the UI | Free of the kernel's choices | A second copy of the same algorithms (§7) |

## Cost

Measured (ADR-0018 V3): an uncached framebuffer write cost 105 to 245 ns a pixel under KVM on an AMD EPYC 7763 (`console.rs`'s figures; one console line of about 40,960 pixels took 4.3 to 4.6 ms). At that rate a full 1280-by-800 frame (1,024,000 pixels) takes about 0.11 to 0.25 s: enough for the first pixels, not for interaction. Write-combining is the later change, made only with a measurement on the same processor. The clear at each hand-over (G1 (a)) costs one such frame. Nothing here touches the switch or system-call paths.

## Threats

The holder of the display sees and draws the whole screen: it could capture what others show, or draw over a trusted prompt. Therefore: one holder at a time, by the kernel (G1 (c)); the screen cleared before each hand-over (G1 (a)); taken back without the holder's help (G1 (b)); no grant beyond the boot proof until the compositor's threat model names the holder; the trusted path and the secure attention key stay the compositor's (§52).

## Tests and controls (built in U1 to U3)

- **U1 (TASKS 237):** `raster.rs`'s host tests move with it; a known frame checked by CRC on the host.
- **U2:** a holder maps the display and writes a pixel; the mapping is not executable; while the display is lent, another process is refused it; a handle to a loan that has ended maps nothing (corrected on 2026-12-03, owner item 465); the handle cannot be duplicated or sent; a process without the capability is refused; the screen is clear when lent; the kernel takes it back when the holder ends, and a panic draws on it.
- **U3:** a carried program draws one frame through U1 into U2's mapping; the boot proof reads it back from the screen and compares it with U1's frame.
- **Controls:** the capability check removed (U2's refusal fails); the clear removed (U2's clear check fails); the take-back removed (the console's line after the proof fails); the renderer altered (U3's comparison fails).

## Migration consequences

The kernel's rasterizer proof depends on the new crate. The image and dependency gates gain one permitted library. The start record will carry the display capability as one of the limits a creator sets, with ADR-0005's other limits (ABI, the owner's).
