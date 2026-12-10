# Example programs

Two small programs in Rust that run on Intuence Operating System. Read one, then see it run.

| Example | What it shows |
|---|---|
| [`isolation`](isolation/src/main.rs) | One program tries to change another program's memory. The kernel ends it, and the other program goes on. |
| [`messages`](messages/src/main.rs) | Two programs send each other messages, and each says what it got. |

**Each example is one program, started twice.** The two copies are two processes, A and B, each with memory of its own. The first argument says which part a copy plays. The kernel gives each of them one end of a channel, so that they can talk.

## See them run

**From this repository, today:** you need `rustup` and QEMU, as [the first page](../../README.md#building-and-running) says. One command builds the system and starts it in a virtual machine, on this terminal:

```bash
cargo xtask run
```

The kernel starts both examples at each boot, late in what it prints. It then stops, and the virtual machine stays. **To leave, press Ctrl-A and then X.** Look for lines like these:

```text
intuence-kernel: user mode: write: isolation: A: I keep the number 42 in my memory, and I tell B where.
intuence-kernel: user mode: write: isolation: B: I will now try to write over A's number.
intuence-kernel: user mode: write: isolation: A: B was ended before it could go on. My number is still 42.
intuence-kernel: user mode: write: isolation: result: works. B could not change A's number, and A went on.
```

**Without Rust:** the developer alpha's download will start the same system and show the same lines. It is not published yet.

## What to know before you write your own

- **A program reaches the system through `system.core` alone,** the library that `intuence-kernel-client` calls. Here that means the calls in each example's `talk.rs`, and the runtime's one call that ends the program.
- **A program cannot be started from a file yet.** The kernel carries these two in its own image.
- **The line a program prints uses a call for development,** `debug_write`. There is no console for programs yet.
- **Nothing here is stable.** The interface's version is 0, and it changes without notice.
- **An example is not a security test.** `isolation` shows one broken rule of many. The kernel's own checks at each boot cover more, and no person has reviewed the system's security yet.
