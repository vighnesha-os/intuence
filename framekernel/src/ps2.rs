//! PS/2 keyboard scan code decoding (CLAUDE.md §56: keyboards; ADR-0022 I3 and I5; TASKS item 289,
//! K1). Scan code set 1, which an i8042 controller delivers once it translates (`src/i8042.rs`), is
//! turned into key events: a physical key, and whether it went down or up. Each key names its usage
//! on the HID keyboard and keypad page (page 0x07), which is what a program receives (ADR-0022 I3).
//! Characters are not made here: the US layout is the library `intuence-keys`, above the kernel.
//!
//! Pure and table-driven, and tested on the host; the kernel's i8042 driver feeds bytes in. The
//! tables are authored here from two documents, read on 2026-12-07 and stated in the project's own
//! words:
//!
//! - each key's set-1 make code, from the scan code table of Microsoft's "Keyboard Input Overview"
//!   (Win32 documentation, page dated 2025-07-14, CC BY 4.0);
//! - each key's usage, from the USB HID Usage Tables 1.7, §10 (USB-IF, 2026-01-27), used as
//!   reasonably necessary to implement them (owner item 510), never copied.
//!
//! Set 1: a make code is one byte, and its break code is the same byte with bit 7 set. `0xE0`
//! introduces an extended key: the arrows, the navigation keys, the right-hand modifiers and so on.
//! `0xE1` introduces Pause: `E1 1D 45` is its make, and by the same rule `E1 9D C5` its break.
//!
//! **Bounded, and nothing guessed** (ADR-0022 I5, KB11). The decoder holds at most the two bytes
//! after an `E1`. A byte or sequence that names no key here gives no event, is counted
//! ([`Decoder::unknown`]) and leaves the decoder ready for the next key. A prefix byte where a
//! key's byte was due ends the broken sequence, which is counted, and starts its own.
//!
//! **What is not here** (not supported, so counted as unknown): F13 to F24, the keypad's `=`, the
//! Power key, the keys of Brazilian and Japanese keyboards, and the bytes some keyboards send
//! around the grey keys under Num Lock or Shift, which the documents read name nowhere. The key
//! beside Enter on a non-US keyboard sends the same code as the US backslash, so it decodes as that
//! key, and the layout above the kernel tells the two apart.
//!
//! **Nothing typed is printed** (KB9): no `Debug` or `Display` on a key, an event or the decoder's
//! state outside the host tests.

/// The usage page of every key: the keyboard and keypad page.
pub const PAGE: u16 = 0x07;

/// A physical key, named by what it is on a US keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(
    not(test),
    allow(
        missing_debug_implementations,
        reason = "KB9: a key is what a person typed"
    )
)]
#[non_exhaustive]
pub enum Key {
    // Letters.
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    // Digits (the number row).
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    // The symbol keys of the main block.
    Grave,
    Minus,
    Equals,
    LeftBracket,
    RightBracket,
    Backslash,
    Semicolon,
    Apostrophe,
    Comma,
    Period,
    Slash,
    /// The key between left Shift and Z on a non-US keyboard.
    NonUsBackslash,
    // Whitespace and editing.
    Space,
    Enter,
    Tab,
    Backspace,
    Escape,
    // Modifiers.
    LeftShift,
    RightShift,
    LeftCtrl,
    RightCtrl,
    LeftAlt,
    RightAlt,
    LeftGui,
    RightGui,
    CapsLock,
    // Navigation and editing (extended).
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    // Function keys.
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // The keys above the navigation block, and the menu key.
    PrintScreen,
    ScrollLock,
    Pause,
    Application,
    // The keypad.
    NumLock,
    KeypadSlash,
    KeypadStar,
    KeypadMinus,
    KeypadPlus,
    KeypadEnter,
    Keypad0,
    Keypad1,
    Keypad2,
    Keypad3,
    Keypad4,
    Keypad5,
    Keypad6,
    Keypad7,
    Keypad8,
    Keypad9,
    KeypadPeriod,
}

impl Key {
    /// The key's usage on page [`PAGE`] (HID Usage Tables §10).
    pub const fn usage(self) -> u16 {
        use Key::*;
        match self {
            A => 0x04,
            B => 0x05,
            C => 0x06,
            D => 0x07,
            E => 0x08,
            F => 0x09,
            G => 0x0A,
            H => 0x0B,
            I => 0x0C,
            J => 0x0D,
            K => 0x0E,
            L => 0x0F,
            M => 0x10,
            N => 0x11,
            O => 0x12,
            P => 0x13,
            Q => 0x14,
            R => 0x15,
            S => 0x16,
            T => 0x17,
            U => 0x18,
            V => 0x19,
            W => 0x1A,
            X => 0x1B,
            Y => 0x1C,
            Z => 0x1D,
            Num1 => 0x1E,
            Num2 => 0x1F,
            Num3 => 0x20,
            Num4 => 0x21,
            Num5 => 0x22,
            Num6 => 0x23,
            Num7 => 0x24,
            Num8 => 0x25,
            Num9 => 0x26,
            Num0 => 0x27,
            Enter => 0x28,
            Escape => 0x29,
            Backspace => 0x2A,
            Tab => 0x2B,
            Space => 0x2C,
            Minus => 0x2D,
            Equals => 0x2E,
            LeftBracket => 0x2F,
            RightBracket => 0x30,
            Backslash => 0x31,
            Semicolon => 0x33,
            Apostrophe => 0x34,
            Grave => 0x35,
            Comma => 0x36,
            Period => 0x37,
            Slash => 0x38,
            CapsLock => 0x39,
            F1 => 0x3A,
            F2 => 0x3B,
            F3 => 0x3C,
            F4 => 0x3D,
            F5 => 0x3E,
            F6 => 0x3F,
            F7 => 0x40,
            F8 => 0x41,
            F9 => 0x42,
            F10 => 0x43,
            F11 => 0x44,
            F12 => 0x45,
            PrintScreen => 0x46,
            ScrollLock => 0x47,
            Pause => 0x48,
            Insert => 0x49,
            Home => 0x4A,
            PageUp => 0x4B,
            Delete => 0x4C,
            End => 0x4D,
            PageDown => 0x4E,
            Right => 0x4F,
            Left => 0x50,
            Down => 0x51,
            Up => 0x52,
            NumLock => 0x53,
            KeypadSlash => 0x54,
            KeypadStar => 0x55,
            KeypadMinus => 0x56,
            KeypadPlus => 0x57,
            KeypadEnter => 0x58,
            Keypad1 => 0x59,
            Keypad2 => 0x5A,
            Keypad3 => 0x5B,
            Keypad4 => 0x5C,
            Keypad5 => 0x5D,
            Keypad6 => 0x5E,
            Keypad7 => 0x5F,
            Keypad8 => 0x60,
            Keypad9 => 0x61,
            Keypad0 => 0x62,
            KeypadPeriod => 0x63,
            NonUsBackslash => 0x64,
            Application => 0x65,
            LeftCtrl => 0xE0,
            LeftShift => 0xE1,
            LeftAlt => 0xE2,
            LeftGui => 0xE3,
            RightCtrl => 0xE4,
            RightShift => 0xE5,
            RightAlt => 0xE6,
            RightGui => 0xE7,
        }
    }
}

/// A decoded key event.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(
    not(test),
    allow(
        missing_debug_implementations,
        reason = "KB9: an event is what a person typed"
    )
)]
pub struct Event {
    pub key: Key,
    /// True on a make code (key down), false on a break code (key up).
    pub pressed: bool,
}

/// The one-byte set-1 make code to [`Key`] table.
const fn base_key(code: u8) -> Option<Key> {
    use Key::*;
    Some(match code {
        0x01 => Escape,
        0x02 => Num1,
        0x03 => Num2,
        0x04 => Num3,
        0x05 => Num4,
        0x06 => Num5,
        0x07 => Num6,
        0x08 => Num7,
        0x09 => Num8,
        0x0A => Num9,
        0x0B => Num0,
        0x0C => Minus,
        0x0D => Equals,
        0x0E => Backspace,
        0x0F => Tab,
        0x10 => Q,
        0x11 => W,
        0x12 => E,
        0x13 => R,
        0x14 => T,
        0x15 => Y,
        0x16 => U,
        0x17 => I,
        0x18 => O,
        0x19 => P,
        0x1A => LeftBracket,
        0x1B => RightBracket,
        0x1C => Enter,
        0x1D => LeftCtrl,
        0x1E => A,
        0x1F => S,
        0x20 => D,
        0x21 => F,
        0x22 => G,
        0x23 => H,
        0x24 => J,
        0x25 => K,
        0x26 => L,
        0x27 => Semicolon,
        0x28 => Apostrophe,
        0x29 => Grave,
        0x2A => LeftShift,
        0x2B => Backslash,
        0x2C => Z,
        0x2D => X,
        0x2E => C,
        0x2F => V,
        0x30 => B,
        0x31 => N,
        0x32 => M,
        0x33 => Comma,
        0x34 => Period,
        0x35 => Slash,
        0x36 => RightShift,
        0x37 => KeypadStar,
        0x38 => LeftAlt,
        0x39 => Space,
        0x3A => CapsLock,
        0x3B => F1,
        0x3C => F2,
        0x3D => F3,
        0x3E => F4,
        0x3F => F5,
        0x40 => F6,
        0x41 => F7,
        0x42 => F8,
        0x43 => F9,
        0x44 => F10,
        0x45 => NumLock,
        0x46 => ScrollLock,
        0x47 => Keypad7,
        0x48 => Keypad8,
        0x49 => Keypad9,
        0x4A => KeypadMinus,
        0x4B => Keypad4,
        0x4C => Keypad5,
        0x4D => Keypad6,
        0x4E => KeypadPlus,
        0x4F => Keypad1,
        0x50 => Keypad2,
        0x51 => Keypad3,
        0x52 => Keypad0,
        0x53 => KeypadPeriod,
        // Print Screen with Alt held (its SysRq code) is the same key.
        0x54 => PrintScreen,
        0x56 => NonUsBackslash,
        0x57 => F11,
        0x58 => F12,
        _ => return None,
    })
}

/// The `E0`-extended make code (low 7 bits) to [`Key`] table.
const fn extended_key(code: u8) -> Option<Key> {
    use Key::*;
    Some(match code {
        0x1C => KeypadEnter,
        0x1D => RightCtrl,
        0x35 => KeypadSlash,
        0x37 => PrintScreen,
        0x38 => RightAlt,
        // Pause with Control held (its Break code) is the same key.
        0x46 => Pause,
        0x47 => Home,
        0x48 => Up,
        0x49 => PageUp,
        0x4B => Left,
        0x4D => Right,
        0x4F => End,
        0x50 => Down,
        0x51 => PageDown,
        0x52 => Insert,
        0x53 => Delete,
        0x5B => LeftGui,
        0x5C => RightGui,
        0x5D => Application,
        _ => return None,
    })
}

/// Pause's two bytes after `E1`, as a make code.
const PAUSE_MAKE: [u8; 2] = [0x1D, 0x45];

/// Where the decoder is between bytes.
#[derive(Clone, Copy, Default)]
enum State {
    /// At rest: the next byte begins a key.
    #[default]
    Idle,
    /// After `E0`.
    Extended,
    /// After `E1`, with the first byte after it once that has come.
    Pause(Option<u8>),
}

/// The incremental decoder: it holds the state of a key's bytes between them, and counts what it
/// could not decode. Its `Debug` shows the count only, never the bytes it holds (KB9).
#[derive(Clone, Copy, Default)]
pub struct Decoder {
    state: State,
    /// Bytes and sequences that named no key, saturating.
    unknown: u32,
}

impl core::fmt::Debug for Decoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Decoder")
            .field("unknown", &self.unknown)
            .finish_non_exhaustive()
    }
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            state: State::Idle,
            unknown: 0,
        }
    }

    /// Feeds one scan code byte; returns a key event once one is complete. A prefix byte, and each
    /// byte of a sequence before its last, returns `None`; so does a byte or sequence that names no
    /// key, which is counted.
    pub fn feed(&mut self, byte: u8) -> Option<Event> {
        let state = core::mem::take(&mut self.state);
        if byte == 0xE0 || byte == 0xE1 {
            if !matches!(state, State::Idle) {
                self.count();
            }
            self.state = if byte == 0xE0 {
                State::Extended
            } else {
                State::Pause(None)
            };
            return None;
        }
        let pressed = byte & 0x80 == 0;
        let key = match state {
            State::Idle => base_key(byte & 0x7F),
            State::Extended => extended_key(byte & 0x7F),
            State::Pause(None) => {
                self.state = State::Pause(Some(byte));
                return None;
            }
            State::Pause(Some(first)) => {
                let both = [first & 0x7F, byte & 0x7F];
                // Both bytes are a make, or both a break: half of each is not Pause.
                (both == PAUSE_MAKE && first & 0x80 == byte & 0x80).then_some(Key::Pause)
            }
        };
        if key.is_none() {
            self.count();
        }
        key.map(|key| Event { key, pressed })
    }

    /// How many bytes and sequences named no key since this decoder was made (saturating).
    pub const fn unknown(&self) -> u32 {
        self.unknown
    }

    /// Whether the decoder is at rest, holding no part of a key.
    pub const fn at_rest(&self) -> bool {
        matches!(self.state, State::Idle)
    }

    fn count(&mut self) {
        self.unknown = self.unknown.saturating_add(1);
    }
}

#[cfg(test)]
mod tests;
