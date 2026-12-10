//! The ring-3 programs of the kernel's IPC boot proof (`ipc_proof`, above the framework;
//! ADR-0005, ADR-0011 N6).
//!
//! They are hand-written assembly, carried in the kernel's read-only image as data: each is
//! copied to a process's code pages, and the kernel executes none of it. Assembling them takes
//! `global_asm!`, so they live here; all safe code can do with one is read its bytes.

use core::arch::global_asm;

use intuence_abi::{Error, signals, syscall as sys};
use intuence_paging::PAGE;

/// The read/write scratch memory of every proof process: these programs use it at fixed
/// addresses.
pub const DATA: u64 = 0x50_0000;
/// The stack of a proof process's thread 0: one page, with no neighbour mapped below it.
pub const STACK: u64 = 0x60_0000;
/// Where a scripted process's script is (read-only to it).
pub const SCRIPT: u64 = 0x54_0000;
/// Where a launched program keeps the RDI its first thread started with: its start record's
/// address (ADR-0005 P6).
pub const ENTRY_RDI: u64 = DATA + 0x600;

global_asm!(
    r#"
    .pushsection .rodata.ipc_programs,"a",@progbits

    // The interpreter: RDI points at a script, a table of 64-byte steps, each
    // number, flags, a0, a1, a2, a3, a4, a5. Bit i of `flags` set means argument i is
    // the address of a handle to load, all 64 bits of it (ADR-0005 Amendment 6, E1), so a
    // handle a call wrote can be used by a later call. After a real call its status is
    // reported, in order. The pseudo-steps: -1 ends the script, -2 copies a u32, -3 reports
    // a u32, -4 faults, -5 copies a u64 (a handle). For the display proof: -10 reports what the a1
    // u32s from a0 hold between them (their OR), -11 writes the u32 a2 to each of the a1 u32s from
    // a0 and then executes SFENCE, so its writes have reached the display, which is write-combining,
    // before its next step (ADR-0021 Amendment 1, the fence rule), -12 does that again and again, counting each time in the u64 at a3, and never ends, and
    // -13 jumps to a0. For the proof of sealed images: -14 calls a0, where there must be a `ret`.
    // (-6 to -8 are the carried Rust interpreter's own.)
    .globl ipc_script_start
    .globl ipc_script_end
    .globl ipc_launched_start

    // A launched process starts here: RDI holds its start record's address (ADR-0005 P6). It
    // keeps that at ENTRY_RDI and runs the script at SCRIPT, falling into the interpreter.
ipc_launched_start:
    mov qword ptr [{ENTRY_RDI}], rdi
    mov edi, {SCRIPT}
ipc_script_start:
    mov rbx, rdi
.Lscript_next:
    mov rax, qword ptr [rbx]
    test rax, rax
    js .Lscript_pseudo
    mov r15, qword ptr [rbx + 8]
    mov rdi, qword ptr [rbx + 16]
    test r15b, 1
    jz .Larg1
    mov rdi, qword ptr [rdi]
.Larg1:
    mov rsi, qword ptr [rbx + 24]
    test r15b, 2
    jz .Larg2
    mov rsi, qword ptr [rsi]
.Larg2:
    mov rdx, qword ptr [rbx + 32]
    test r15b, 4
    jz .Larg3
    mov rdx, qword ptr [rdx]
.Larg3:
    mov r10, qword ptr [rbx + 40]
    test r15b, 8
    jz .Larg4
    mov r10, qword ptr [r10]
.Larg4:
    mov r8, qword ptr [rbx + 48]
    test r15b, 16
    jz .Larg5
    mov r8, qword ptr [r8]
.Larg5:
    mov r9, qword ptr [rbx + 56]
    test r15b, 32
    jz .Lscript_call
    mov r9, qword ptr [r9]
.Lscript_call:
    syscall
    mov rdi, rax
    mov eax, {DEBUG_REPORT}
    syscall
.Lscript_step:
    add rbx, 64
    jmp .Lscript_next
.Lscript_pseudo:
    cmp rax, -2
    je .Lscript_mov32
    cmp rax, -3
    je .Lscript_report32
    cmp rax, -4
    je .Lscript_fault
    cmp rax, -5
    je .Lscript_mov64
    cmp rax, -10
    je .Lscript_or32
    cmp rax, -11
    je .Lscript_fill32
    cmp rax, -12
    je .Lscript_draw
    cmp rax, -13
    je .Lscript_jump
    cmp rax, -14
    je .Lscript_callee
    // -1: the end of the script.
    xor edi, edi
.Lscript_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lscript_exit
.Lscript_mov32:
    mov rdi, qword ptr [rbx + 16]
    mov edi, dword ptr [rdi]
    mov rsi, qword ptr [rbx + 24]
    mov dword ptr [rsi], edi
    jmp .Lscript_step
.Lscript_mov64:
    mov rdi, qword ptr [rbx + 16]
    mov rdi, qword ptr [rdi]
    mov rsi, qword ptr [rbx + 24]
    mov qword ptr [rsi], rdi
    jmp .Lscript_step
.Lscript_report32:
    mov rdi, qword ptr [rbx + 16]
    mov edi, dword ptr [rdi]
    mov eax, {DEBUG_REPORT}
    syscall
    jmp .Lscript_step
.Lscript_or32:
    mov rsi, qword ptr [rbx + 16]
    mov rcx, qword ptr [rbx + 24]
    xor edi, edi
.Lscript_or32_next:
    or edi, dword ptr [rsi]
    add rsi, 4
    dec rcx
    jnz .Lscript_or32_next
    mov eax, {DEBUG_REPORT}
    syscall
    jmp .Lscript_step
.Lscript_fill32:
    mov rdi, qword ptr [rbx + 16]
    mov rcx, qword ptr [rbx + 24]
    mov eax, dword ptr [rbx + 32]
    rep stosd
    sfence
    jmp .Lscript_step
.Lscript_draw:
    mov rdi, qword ptr [rbx + 16]
    mov rcx, qword ptr [rbx + 24]
    mov eax, dword ptr [rbx + 32]
    rep stosd
    mov rsi, qword ptr [rbx + 40]
    inc qword ptr [rsi]
    jmp .Lscript_draw
.Lscript_jump:
    jmp qword ptr [rbx + 16]
.Lscript_callee:
    call qword ptr [rbx + 16]
    jmp .Lscript_step
.Lscript_fault:
    ud2
ipc_script_end:

    // Ping: the channel handle at DATA, the round count at DATA + 8. Each round writes the
    // round number, waits, reads the reply and checks it is one more.
    .globl ipc_ping_start
    .globl ipc_ping_end
ipc_ping_start:
    mov r12, qword ptr [{DATA}]
    mov r13, qword ptr [{DATA} + 8]
    xor ebx, ebx
.Lping_loop:
    mov qword ptr [{DATA} + 0x100], rbx
    mov rdi, r12
    mov esi, {DATA} + 0x100
    mov edx, 8
    xor r10d, r10d
    xor r8d, r8d
    mov eax, {CHANNEL_WRITE}
    syscall
    test rax, rax
    jnz .Lping_fail
    mov rdi, r12
    mov esi, {READABLE}
    mov rdx, -1
    mov r10d, {DATA} + 0x240
    mov eax, {WAIT_ONE}
    syscall
    test rax, rax
    jnz .Lping_fail
    mov rdi, r12
    mov esi, {DATA} + 0x140
    mov edx, 16
    xor r10d, r10d
    xor r8d, r8d
    mov r9d, {DATA} + 0x248
    mov eax, {CHANNEL_READ}
    syscall
    test rax, rax
    jnz .Lping_fail
    lea rax, [rbx + 1]
    cmp qword ptr [{DATA} + 0x140], rax
    jne .Lping_wrong
    cmp dword ptr [{DATA} + 0x24C], 8
    jne .Lping_wrong
    inc rbx
    cmp rbx, r13
    jne .Lping_loop
    mov rdi, rbx
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lping_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lping_exit
.Lping_wrong:
    mov rdi, -1
    jmp .Lping_report
.Lping_fail:
    mov rdi, rax
.Lping_report:
    mov eax, {DEBUG_REPORT}
    syscall
    mov edi, 1
    jmp .Lping_exit
ipc_ping_end:

    // Pong: waits for each round number, checks it, and answers one more.
    .globl ipc_pong_start
    .globl ipc_pong_end
ipc_pong_start:
    mov r12, qword ptr [{DATA}]
    mov r13, qword ptr [{DATA} + 8]
    xor ebx, ebx
.Lpong_loop:
    mov rdi, r12
    mov esi, {READABLE}
    mov rdx, -1
    mov r10d, {DATA} + 0x240
    mov eax, {WAIT_ONE}
    syscall
    test rax, rax
    jnz .Lpong_fail
    mov rdi, r12
    mov esi, {DATA} + 0x140
    mov edx, 16
    xor r10d, r10d
    xor r8d, r8d
    mov r9d, {DATA} + 0x248
    mov eax, {CHANNEL_READ}
    syscall
    test rax, rax
    jnz .Lpong_fail
    mov rax, qword ptr [{DATA} + 0x140]
    cmp rax, rbx
    jne .Lpong_wrong
    inc rax
    mov qword ptr [{DATA} + 0x100], rax
    mov rdi, r12
    mov esi, {DATA} + 0x100
    mov edx, 8
    xor r10d, r10d
    xor r8d, r8d
    mov eax, {CHANNEL_WRITE}
    syscall
    test rax, rax
    jnz .Lpong_fail
    inc rbx
    cmp rbx, r13
    jne .Lpong_loop
    mov rdi, rbx
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lpong_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lpong_exit
.Lpong_wrong:
    mov rdi, -1
    jmp .Lpong_report
.Lpong_fail:
    mov rdi, rax
.Lpong_report:
    mov eax, {DEBUG_REPORT}
    syscall
    mov edi, 1
    jmp .Lpong_exit
ipc_pong_end:

    // Touch: RDI points at four u64s: an address, two counts and a word. Until the word is not 0 it
    // asks for a memory object with the request at the address, which the kernel reads there and
    // refuses. The first count is of the calls that could read it, the second of those that could
    // not. Any other answer is reported, and ends it.
    .globl ipc_touch_start
    .globl ipc_touch_end
ipc_touch_start:
    mov rbx, rdi
.Ltouch_next:
    cmp qword ptr [rbx + 24], 0
    jne .Ltouch_stop
    mov rdi, qword ptr [rbx]
    lea rsi, [rbx + 32]
    mov eax, {MEMORY_OBJECT_CREATE}
    syscall
    cmp rax, {INVALID_ARGS}
    je .Ltouch_read
    cmp rax, {FAULT}
    je .Ltouch_unread
    mov rdi, rax
    mov eax, {DEBUG_REPORT}
    syscall
    mov edi, 1
    jmp .Ltouch_exit
.Ltouch_read:
    inc qword ptr [rbx + 8]
    jmp .Ltouch_next
.Ltouch_unread:
    inc qword ptr [rbx + 16]
    jmp .Ltouch_next
.Ltouch_stop:
    xor edi, edi
.Ltouch_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Ltouch_exit
ipc_touch_end:

    // The register convention (P4): every register but RAX, RCX and R11 survives a call.
    .globl ipc_regs_start
    .globl ipc_regs_end
ipc_regs_start:
    mov rbx, 0x1111111111111111
    mov rbp, 0x2222222222222222
    mov rdi, 0x3333333333333333
    mov rsi, 0x4444444444444444
    mov rdx, 0x5555555555555555
    mov r8, 0x6666666666666666
    mov r9, 0x7777777777777777
    mov r10, 0x8888888888888888
    mov r12, 0x9999999999999999
    mov r13, 0xAAAAAAAAAAAAAAAA
    mov r14, 0xBBBBBBBBBBBBBBBB
    mov r15, 0xCCCCCCCCCCCCCCCC
    mov eax, {UNKNOWN_CALL}
    syscall
    cmp rax, {NOT_SUPPORTED}
    jne .Lregs_wrong
    mov rcx, 0x1111111111111111
    cmp rbx, rcx
    jne .Lregs_wrong
    mov rcx, 0x2222222222222222
    cmp rbp, rcx
    jne .Lregs_wrong
    mov rcx, 0x3333333333333333
    cmp rdi, rcx
    jne .Lregs_wrong
    mov rcx, 0x4444444444444444
    cmp rsi, rcx
    jne .Lregs_wrong
    mov rcx, 0x5555555555555555
    cmp rdx, rcx
    jne .Lregs_wrong
    mov rcx, 0x6666666666666666
    cmp r8, rcx
    jne .Lregs_wrong
    mov rcx, 0x7777777777777777
    cmp r9, rcx
    jne .Lregs_wrong
    mov rcx, 0x8888888888888888
    cmp r10, rcx
    jne .Lregs_wrong
    mov rcx, 0x9999999999999999
    cmp r12, rcx
    jne .Lregs_wrong
    mov rcx, 0xAAAAAAAAAAAAAAAA
    cmp r13, rcx
    jne .Lregs_wrong
    mov rcx, 0xBBBBBBBBBBBBBBBB
    cmp r14, rcx
    jne .Lregs_wrong
    mov rcx, 0xCCCCCCCCCCCCCCCC
    cmp r15, rcx
    jne .Lregs_wrong
    cmp rsp, {STACK_TOP}
    jne .Lregs_wrong
    xor edi, edi
    jmp .Lregs_report
.Lregs_wrong:
    mov edi, 1
.Lregs_report:
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lregs_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lregs_exit
ipc_regs_end:

    // A program that loads a null selector into GS, makes a call and runs through timer
    // interrupts, then reports the selector is still what it loaded.
    .globl ipc_gs_start
    .globl ipc_gs_end
ipc_gs_start:
    xor eax, eax
    mov gs, ax
    mov edi, 1
    mov eax, {DEBUG_REPORT}
    syscall
    mov ecx, {SPIN}
.Lgs_spin:
    dec ecx
    jnz .Lgs_spin
    mov eax, gs
    movzx edi, ax
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lgs_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lgs_exit
ipc_gs_end:

    // A program that sets RFLAGS.AC and runs through timer interrupts and a system call
    // with it set.
    .globl ipc_ac_start
    .globl ipc_ac_end
ipc_ac_start:
    pushfq
    or dword ptr [rsp], 0x40000
    popfq
    mov ecx, {SPIN}
.Lac_spin:
    dec ecx
    jnz .Lac_spin
    pushfq
    pop rdi
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lac_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lac_exit
ipc_ac_end:

    // Without the developer calls: both must come back NOT_SUPPORTED, and it exits with 0
    // if the first did.
    .globl ipc_nodebug_start
    .globl ipc_nodebug_end
ipc_nodebug_start:
    xor edi, edi
    xor esi, esi
    mov eax, {DEBUG_WRITE}
    syscall
    cmp rax, {NOT_SUPPORTED}
    setne al
    movzx edi, al
    mov eax, {DEBUG_REPORT}
    syscall
.Lnodebug_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lnodebug_exit
ipc_nodebug_end:

    // `sidt` from ring 3: with UMIP on it is a #GP, and the kernel's IDT address stays secret.
    .globl ipc_sidt_start
    .globl ipc_sidt_end
ipc_sidt_start:
    sidt [{DATA} + 0x100]
    mov edi, 1
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lsidt_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lsidt_exit
ipc_sidt_end:

    // Sets RFLAGS.TF: the next instruction traps to #DB, which the kernel takes on its own
    // interrupt stack and answers by ending the thread.
    .globl ipc_step_start
    .globl ipc_step_end
ipc_step_start:
    pushfq
    or dword ptr [rsp], 0x100
    popfq
    nop
    mov edi, 1
    mov eax, {DEBUG_REPORT}
    syscall
    xor edi, edi
.Lstep_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lstep_exit
ipc_step_end:

    // R&D item 4 (never merged): SHA-256 with the SHA extensions, in ring 3, over the padded
    // message the kernel wrote at DATA + 0x1000 (DATA + 0x10 blocks of 64 bytes), DATA + 8 times,
    // each time timed; written from Intel's SDM entries for SHA256RNDS2, SHA256MSG1 and SHA256MSG2
    // and from FIPS 180-4. Reports: the sum of the ticks, the digest (4 reports, h0..h7 as two
    // dwords each), then 120 reports of two counts of 64 ticks each. Exit status 0, or 2 if the
    // processor lacks SHA, SSE4.1 or SSSE3.
    .globl ipc_sha_start
    .globl ipc_sha_end
ipc_sha_start:
    xor eax, eax
    cpuid
    cmp eax, 7
    jb .Lsha_missing
    mov eax, 7
    xor ecx, ecx
    cpuid
    bt ebx, 29
    jnc .Lsha_missing
    mov eax, 1
    cpuid
    bt ecx, 19
    jnc .Lsha_missing
    bt ecx, 9
    jnc .Lsha_missing
    mov r13, qword ptr [{DATA} + 8]
    mov r14, qword ptr [{DATA} + 0x10]
    mov r12d, {DATA} + 0x3000
    xor ebx, ebx
    xor r15d, r15d
    lea r8, [rip + .Lsha_k]
    movdqu xmm7, xmmword ptr [rip + .Lsha_mask]
.Lsha_loop:
    lfence
    rdtsc
    lfence
    shl rdx, 32
    or rax, rdx
    mov rbp, rax
    // h0..h3 and h4..h7, as ABEF in xmm1 and CDGH in xmm2.
    movdqu xmm1, xmmword ptr [rip + .Lsha_iv]
    movdqu xmm2, xmmword ptr [rip + .Lsha_iv + 16]
    pshufd xmm1, xmm1, 0xB1
    pshufd xmm2, xmm2, 0x1B
    movdqa xmm10, xmm1
    palignr xmm1, xmm2, 8
    pblendw xmm2, xmm10, 0xF0
    mov rsi, {DATA} + 0x1000
    mov r9, r14
.Lsha_block:
    movdqa xmm8, xmm1
    movdqa xmm9, xmm2
    movdqu xmm3, xmmword ptr [rsi]
    pshufb xmm3, xmm7
    movdqu xmm4, xmmword ptr [rsi + 16]
    pshufb xmm4, xmm7
    movdqu xmm5, xmmword ptr [rsi + 32]
    pshufb xmm5, xmm7
    movdqu xmm6, xmmword ptr [rsi + 48]
    pshufb xmm6, xmm7
    mov rcx, r8
    mov r10d, 12
.Lsha_scheduled:
    movdqu xmm0, xmmword ptr [rcx]
    paddd xmm0, xmm3
    sha256rnds2 xmm2, xmm1
    pshufd xmm0, xmm0, 0x0E
    sha256rnds2 xmm1, xmm2
    movdqa xmm10, xmm6
    palignr xmm10, xmm5, 4
    sha256msg1 xmm3, xmm4
    paddd xmm3, xmm10
    sha256msg2 xmm3, xmm6
    movdqa xmm10, xmm3
    movdqa xmm3, xmm4
    movdqa xmm4, xmm5
    movdqa xmm5, xmm6
    movdqa xmm6, xmm10
    add rcx, 16
    dec r10d
    jnz .Lsha_scheduled
    mov r10d, 4
.Lsha_last:
    movdqu xmm0, xmmword ptr [rcx]
    paddd xmm0, xmm3
    sha256rnds2 xmm2, xmm1
    pshufd xmm0, xmm0, 0x0E
    sha256rnds2 xmm1, xmm2
    movdqa xmm3, xmm4
    movdqa xmm4, xmm5
    movdqa xmm5, xmm6
    add rcx, 16
    dec r10d
    jnz .Lsha_last
    paddd xmm1, xmm8
    paddd xmm2, xmm9
    add rsi, 64
    dec r9
    jnz .Lsha_block
    // Back to h0..h3 and h4..h7.
    pshufd xmm1, xmm1, 0x1B
    pshufd xmm2, xmm2, 0xB1
    movdqa xmm10, xmm1
    pblendw xmm1, xmm2, 0xF0
    palignr xmm2, xmm10, 8
    movdqu xmmword ptr [{DATA} + 0x40], xmm1
    movdqu xmmword ptr [{DATA} + 0x50], xmm2
    lfence
    rdtsc
    lfence
    shl rdx, 32
    or rax, rdx
    sub rax, rbp
    add r15, rax
    shr rax, 6
    cmp rax, 239
    jbe .Lsha_count
    mov eax, 239
.Lsha_count:
    inc dword ptr [r12 + rax * 4]
    inc rbx
    cmp rbx, r13
    jne .Lsha_loop
    mov rdi, r15
    mov eax, {DEBUG_REPORT}
    syscall
    xor ebx, ebx
.Lsha_digest:
    mov rdi, qword ptr [{DATA} + 0x40 + rbx * 8]
    mov eax, {DEBUG_REPORT}
    syscall
    inc rbx
    cmp rbx, 4
    jne .Lsha_digest
    xor ebx, ebx
.Lsha_report:
    mov rdi, qword ptr [r12 + rbx * 8]
    mov eax, {DEBUG_REPORT}
    syscall
    inc rbx
    cmp rbx, 120
    jne .Lsha_report
    xor edi, edi
    jmp .Lsha_exit
.Lsha_missing:
    mov edi, 2
.Lsha_exit:
    mov eax, {THREAD_EXIT}
    syscall
    jmp .Lsha_exit
.Lsha_k:
    .long 0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5
    .long 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5
    .long 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3
    .long 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174
    .long 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc
    .long 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da
    .long 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7
    .long 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967
    .long 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13
    .long 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85
    .long 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3
    .long 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070
    .long 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5
    .long 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3
    .long 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208
    .long 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
.Lsha_iv:
    .long 0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a
    .long 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19
.Lsha_mask:
    .byte 3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12
ipc_sha_end:

    .popsection
"#,
    DATA = const DATA,
    ENTRY_RDI = const ENTRY_RDI,
    SCRIPT = const SCRIPT,
    DEBUG_REPORT = const sys::DEBUG_REPORT,
    THREAD_EXIT = const sys::THREAD_EXIT,
    DEBUG_WRITE = const sys::DEBUG_WRITE,
    CHANNEL_WRITE = const sys::CHANNEL_WRITE,
    CHANNEL_READ = const sys::CHANNEL_READ,
    WAIT_ONE = const sys::WAIT_ONE,
    MEMORY_OBJECT_CREATE = const sys::MEMORY_OBJECT_CREATE,
    INVALID_ARGS = const Error::InvalidArgs.raw(),
    FAULT = const Error::Fault.raw(),
    READABLE = const signals::READABLE,
    UNKNOWN_CALL = const 999u64,
    NOT_SUPPORTED = const Error::NotSupported.raw(),
    STACK_TOP = const STACK + PAGE,
    SPIN = const 30_000_000u32,
);

// SAFETY: these symbols are defined by the `global_asm!` above, in the kernel's read-only
// image; only their addresses are used.
unsafe extern "C" {
    static ipc_launched_start: u8;
    static ipc_script_start: u8;
    static ipc_script_end: u8;
    static ipc_ping_start: u8;
    static ipc_ping_end: u8;
    static ipc_pong_start: u8;
    static ipc_pong_end: u8;
    static ipc_touch_start: u8;
    static ipc_touch_end: u8;
    static ipc_regs_start: u8;
    static ipc_regs_end: u8;
    static ipc_gs_start: u8;
    static ipc_gs_end: u8;
    static ipc_ac_start: u8;
    static ipc_ac_end: u8;
    static ipc_nodebug_start: u8;
    static ipc_nodebug_end: u8;
    static ipc_sidt_start: u8;
    static ipc_sidt_end: u8;
    static ipc_step_start: u8;
    static ipc_step_end: u8;
    static ipc_sha_start: u8;
    static ipc_sha_end: u8;
}

/// The bytes between two labels of the image.
fn between(start: *const u8, end: *const u8) -> &'static [u8] {
    // SAFETY: `start..end` delimit a program in the kernel's read-only image, which is
    // mapped and unchanging for as long as the kernel runs; `end` is not below `start`.
    unsafe { core::slice::from_raw_parts(start, end.addr().saturating_sub(start.addr())) }
}

/// The script interpreter: RDI names a table of calls, each reported in order.
pub fn script() -> &'static [u8] {
    between(&raw const ipc_script_start, &raw const ipc_script_end)
}

/// A launched program: keeps the start record's address it finds in RDI at [`ENTRY_RDI`], then
/// interprets the script at [`SCRIPT`].
pub fn launched() -> &'static [u8] {
    between(&raw const ipc_launched_start, &raw const ipc_script_end)
}

/// Writes each round number on a channel, then reads and checks the reply.
pub fn ping() -> &'static [u8] {
    between(&raw const ipc_ping_start, &raw const ipc_ping_end)
}

/// Waits for each round number, checks it, and answers one more.
pub fn pong() -> &'static [u8] {
    between(&raw const ipc_pong_start, &raw const ipc_pong_end)
}

/// Has the kernel read the same address again and again, and counts the times it could and could not.
pub fn touch() -> &'static [u8] {
    between(&raw const ipc_touch_start, &raw const ipc_touch_end)
}

/// Checks that every register but RAX, RCX and R11 survives a system call.
pub fn regs() -> &'static [u8] {
    between(&raw const ipc_regs_start, &raw const ipc_regs_end)
}

/// Loads a null GS and checks it survives a call and timer interrupts.
pub fn gs() -> &'static [u8] {
    between(&raw const ipc_gs_start, &raw const ipc_gs_end)
}

/// Sets RFLAGS.AC and runs through timer interrupts and a system call.
pub fn ac() -> &'static [u8] {
    between(&raw const ipc_ac_start, &raw const ipc_ac_end)
}

/// Makes the developer calls, which must come back as not supported.
pub fn nodebug() -> &'static [u8] {
    between(&raw const ipc_nodebug_start, &raw const ipc_nodebug_end)
}

/// Runs `sidt`, which must fault with UMIP on.
pub fn sidt() -> &'static [u8] {
    between(&raw const ipc_sidt_start, &raw const ipc_sidt_end)
}

/// Sets RFLAGS.TF, so that the next instruction traps to #DB.
pub fn step() -> &'static [u8] {
    between(&raw const ipc_step_start, &raw const ipc_step_end)
}

/// R&D item 4 (never merged): SHA-256 with the SHA extensions over the padded message at
/// `DATA + 0x1000`, `DATA + 0x10` blocks long, `DATA + 8` times, each timed in ring 3. It reports
/// the sum of the ticks, the digest as four reports, then 120 reports of two counts of 64 ticks;
/// it exits with 2 if the processor lacks SHA, SSE4.1 or SSSE3.
pub fn sha() -> &'static [u8] {
    between(&raw const ipc_sha_start, &raw const ipc_sha_end)
}
