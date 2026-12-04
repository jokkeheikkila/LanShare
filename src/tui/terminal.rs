use std::io::{self, Read, Write};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyEvent {
    Char(char),
    Paste(String),
    Enter,
    Backspace,
    Delete,
    Tab,
    BackTab,
    Esc,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    CtrlC,
    CtrlU,
    CtrlV,
    CtrlY,
    CtrlInsert,
    ShiftInsert,
    ScrollUp,
    ScrollDown,
    MouseClick { col: usize, row: usize },
}

// ============================================================================
// Cross-Platform Raw Terminal Guard & Non-Blocking Input Reader
// ============================================================================

pub struct TerminalGuard {
    #[cfg(unix)]
    orig_termios: Option<libc::termios>,
    #[cfg(windows)]
    orig_in_mode: u32,
    #[cfg(windows)]
    orig_out_mode: u32,
}

impl TerminalGuard {
    pub fn enter() -> io::Result<Self> {
        #[cfg(unix)]
        let guard = {
            // SAFETY: `libc::termios` is a plain C struct with valid all-zero bit pattern before `tcgetattr`.
            let mut termios: libc::termios = unsafe { std::mem::zeroed() };
            // SAFETY: `STDIN_FILENO` is a valid fd and `&mut termios` is valid for writes.
            let orig = if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut termios) } == 0 {
                let saved = termios;
                termios.c_iflag &=
                    !(libc::IXON | libc::ICRNL | libc::BRKINT | libc::INPCK | libc::ISTRIP);
                termios.c_oflag &= !(libc::OPOST);
                termios.c_cflag |= libc::CS8;
                termios.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
                termios.c_cc[libc::VMIN] = 0;
                termios.c_cc[libc::VTIME] = 0;
                // SAFETY: `&termios` points to an initialized `libc::termios` structure.
                unsafe {
                    libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &termios);
                }
                Some(saved)
            } else {
                None
            };
            Self { orig_termios: orig }
        };

        #[cfg(windows)]
        let guard = {
            extern "system" {
                fn GetStdHandle(nStdHandle: u32) -> isize;
                fn GetConsoleMode(hConsoleHandle: isize, lpMode: *mut u32) -> i32;
                fn SetConsoleMode(hConsoleHandle: isize, dwMode: u32) -> i32;
            }
            const STD_INPUT_HANDLE: u32 = (-10i32) as u32;
            const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
            const ENABLE_ECHO_INPUT: u32 = 0x0004;
            const ENABLE_LINE_INPUT: u32 = 0x0002;
            const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
            const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;
            const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

            let mut orig_in = 0u32;
            let mut orig_out = 0u32;
            // SAFETY: Standard Win32 console APIs operating on valid stack output integers.
            unsafe {
                let h_in = GetStdHandle(STD_INPUT_HANDLE);
                let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
                GetConsoleMode(h_in, &mut orig_in);
                GetConsoleMode(h_out, &mut orig_out);
                let new_in = (orig_in
                    & !(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT))
                    | ENABLE_VIRTUAL_TERMINAL_INPUT;
                let new_out = orig_out | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
                SetConsoleMode(h_in, new_in);
                SetConsoleMode(h_out, new_out);
            }
            Self {
                orig_in_mode: orig_in,
                orig_out_mode: orig_out,
            }
        };

        let mut stdout = io::stdout();
        stdout.write_all(b"\x1b[?1049h\x1b[?25l\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[2J")?;
        stdout.flush()?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(b"\x1b[?1006l\x1b[?1000l\x1b[?2004l\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = stdout.flush();

        #[cfg(unix)]
        if let Some(ref orig) = self.orig_termios {
            // SAFETY: `orig` is a valid `libc::termios` previously populated by `tcgetattr`.
            unsafe {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, orig);
            }
        }

        #[cfg(windows)]
        // SAFETY: Restores console modes captured earlier in `TerminalGuard::enter`.
        unsafe {
            extern "system" {
                fn GetStdHandle(nStdHandle: u32) -> isize;
                fn SetConsoleMode(hConsoleHandle: isize, dwMode: u32) -> i32;
            }
            const STD_INPUT_HANDLE: u32 = (-10i32) as u32;
            const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
            let h_in = GetStdHandle(STD_INPUT_HANDLE);
            let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
            SetConsoleMode(h_in, self.orig_in_mode);
            SetConsoleMode(h_out, self.orig_out_mode);
        }
    }
}

pub fn terminal_size() -> (usize, usize) {
    #[cfg(unix)]
    // SAFETY: `ws` is a POD struct zeroed before `ioctl(TIOCGWINSZ)` writes terminal dimensions.
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0
            && ws.ws_col > 0
            && ws.ws_row > 0
        {
            return (ws.ws_col as usize, ws.ws_row as usize);
        }
    }

    #[cfg(windows)]
    // SAFETY: Standard Win32 console buffer query with a properly sized stack output struct.
    unsafe {
        #[repr(C)]
        struct Coord {
            x: i16,
            y: i16,
        }
        #[repr(C)]
        struct SmallRect {
            left: i16,
            top: i16,
            right: i16,
            bottom: i16,
        }
        #[repr(C)]
        struct ConsoleScreenBufferInfo {
            size: Coord,
            cursor_pos: Coord,
            attributes: u16,
            window: SmallRect,
            max_window_size: Coord,
        }
        extern "system" {
            fn GetStdHandle(nStdHandle: u32) -> isize;
            fn GetConsoleScreenBufferInfo(
                hConsoleOutput: isize,
                lpConsoleScreenBufferInfo: *mut ConsoleScreenBufferInfo,
            ) -> i32;
        }
        const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
        let mut info: ConsoleScreenBufferInfo = std::mem::zeroed();
        let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
        if GetConsoleScreenBufferInfo(h_out, &mut info) != 0 {
            let cols = (info.window.right - info.window.left + 1) as usize;
            let rows = (info.window.bottom - info.window.top + 1) as usize;
            if cols > 0 && rows > 0 {
                return (cols, rows);
            }
        }
    }

    (100, 30)
}

pub fn poll_key_events() -> Vec<KeyEvent> {
    #[cfg(windows)]
    // SAFETY: `_kbhit` is a stateless CRT check taking no pointers.
    unsafe {
        extern "C" {
            fn _kbhit() -> i32;
        }
        if _kbhit() == 0 {
            return Vec::new();
        }
    }

    let mut buf = [0u8; 4096];
    let n = match io::stdin().read(&mut buf) {
        Ok(0) | Err(_) => return Vec::new(),
        Ok(n) => n,
    };
    parse_key_events(&buf[..n])
}

pub fn parse_key_events(bytes: &[u8]) -> Vec<KeyEvent> {
    let mut events = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let (ev, consumed) = parse_next_key_event(&bytes[offset..]);
        if let Some(key) = ev {
            events.push(key);
        }
        offset += consumed.max(1);
    }
    events
}

pub fn parse_key_bytes(bytes: &[u8]) -> Option<KeyEvent> {
    parse_key_events(bytes).into_iter().next()
}

fn parse_next_key_event(bytes: &[u8]) -> (Option<KeyEvent>, usize) {
    if bytes.is_empty() {
        return (None, 0);
    }

    // 1. Bracketed paste: \x1b[200~ ... \x1b[201~
    const PASTE_START: &[u8] = b"\x1b[200~";
    const PASTE_END: &[u8] = b"\x1b[201~";
    if bytes.starts_with(PASTE_START) {
        let rest = &bytes[PASTE_START.len()..];
        let (content_bytes, consumed) =
            if let Some(end_idx) = rest.windows(PASTE_END.len()).position(|w| w == PASTE_END) {
                (
                    &rest[..end_idx],
                    PASTE_START.len() + end_idx + PASTE_END.len(),
                )
            } else {
                (rest, bytes.len())
            };
        if let Ok(text) = std::str::from_utf8(content_bytes) {
            let clean: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
            return (Some(KeyEvent::Paste(clean)), consumed);
        }
        return (None, consumed);
    }

    // 2. Control characters & special keys
    match bytes[0] {
        3 => return (Some(KeyEvent::CtrlC), 1),
        21 => return (Some(KeyEvent::CtrlU), 1),
        22 => return (Some(KeyEvent::CtrlV), 1),
        25 => return (Some(KeyEvent::CtrlY), 1),
        9 => return (Some(KeyEvent::Tab), 1),
        13 => {
            let consumed = if bytes.get(1) == Some(&10) { 2 } else { 1 };
            return (Some(KeyEvent::Enter), consumed);
        }
        10 => return (Some(KeyEvent::Enter), 1),
        8 | 127 => return (Some(KeyEvent::Backspace), 1),
        27 => {
            if bytes.len() == 1 {
                return (Some(KeyEvent::Esc), 1);
            }
            if bytes.starts_with(b"\x1b[<") {
                if let Ok(s) = std::str::from_utf8(&bytes[3..]) {
                    if let Some(term_idx) = s.find(['M', 'm']) {
                        let consumed = 3 + term_idx + 1;
                        let is_press = s.as_bytes()[term_idx] == b'M';
                        let content = &s[..term_idx];
                        let mut parts = content.split(';');
                        if let (Some(btn_s), Some(col_s), Some(row_s)) =
                            (parts.next(), parts.next(), parts.next())
                        {
                            if let (Ok(btn), Ok(col), Ok(row)) = (
                                btn_s.parse::<usize>(),
                                col_s.parse::<usize>(),
                                row_s.parse::<usize>(),
                            ) {
                                let col_0 = col.saturating_sub(1);
                                let row_0 = row.saturating_sub(1);
                                if btn == 64 {
                                    return (Some(KeyEvent::ScrollUp), consumed);
                                } else if btn == 65 {
                                    return (Some(KeyEvent::ScrollDown), consumed);
                                } else if is_press && btn == 0 {
                                    return (
                                        Some(KeyEvent::MouseClick {
                                            col: col_0,
                                            row: row_0,
                                        }),
                                        consumed,
                                    );
                                }
                            }
                        }
                        return (None, consumed);
                    }
                }
                return (None, bytes.len());
            }
            if bytes[1] == b'[' {
                if let Some(term_rel) = bytes[2..].iter().position(
                    |&b| matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'~' | b'^' | b'$' | b'@'),
                ) {
                    let seq = &bytes[..2 + term_rel + 1];
                    let ev = if seq == b"\x1b[A" {
                        Some(KeyEvent::Up)
                    } else if seq == b"\x1b[B" {
                        Some(KeyEvent::Down)
                    } else if seq == b"\x1b[C" {
                        Some(KeyEvent::Right)
                    } else if seq == b"\x1b[D" {
                        Some(KeyEvent::Left)
                    } else if seq == b"\x1b[H" || seq == b"\x1b[1~" || seq == b"\x1b[7~" {
                        Some(KeyEvent::Home)
                    } else if seq == b"\x1b[F" || seq == b"\x1b[4~" || seq == b"\x1b[8~" {
                        Some(KeyEvent::End)
                    } else if seq == b"\x1b[Z" {
                        Some(KeyEvent::BackTab)
                    } else if seq == b"\x1b[11~" || seq == b"\x1b[1P" {
                        Some(KeyEvent::F(1))
                    } else if seq == b"\x1b[12~" || seq == b"\x1b[1Q" {
                        Some(KeyEvent::F(2))
                    } else if seq == b"\x1b[13~" || seq == b"\x1b[1R" {
                        Some(KeyEvent::F(3))
                    } else if seq == b"\x1b[14~" || seq == b"\x1b[1S" {
                        Some(KeyEvent::F(4))
                    } else if seq == b"\x1b[15~" {
                        Some(KeyEvent::F(5))
                    } else if seq == b"\x1b[2^"
                        || seq == b"\x1b[0;5~"
                        || seq == b"\x1b[1;5p"
                        || seq.starts_with(b"\x1b[2;5")
                        || seq.starts_with(b"\x1b[2;6")
                        || seq.starts_with(b"\x1b[57348;5")
                        || seq.starts_with(b"\x1b[57348;6")
                    {
                        Some(KeyEvent::CtrlInsert)
                    } else if seq == b"\x1b[2~" || seq == b"\x1b[2$" || seq.starts_with(b"\x1b[2;2")
                    {
                        Some(KeyEvent::ShiftInsert)
                    } else if seq == b"\x1b[3~" {
                        Some(KeyEvent::Delete)
                    } else if seq == b"\x1b[5~" {
                        Some(KeyEvent::PageUp)
                    } else if seq == b"\x1b[6~" {
                        Some(KeyEvent::PageDown)
                    } else {
                        None
                    };
                    return (ev, seq.len());
                }
                return (Some(KeyEvent::Esc), 1);
            } else if bytes[1] == b'O' && bytes.len() >= 3 {
                let ev = match bytes[2] {
                    b'P' => Some(KeyEvent::F(1)),
                    b'Q' => Some(KeyEvent::F(2)),
                    b'R' => Some(KeyEvent::F(3)),
                    b'S' => Some(KeyEvent::F(4)),
                    b'H' => Some(KeyEvent::Home),
                    b'F' => Some(KeyEvent::End),
                    _ => None,
                };
                return (ev, 3);
            }
            return (Some(KeyEvent::Esc), 1);
        }
        _ => {}
    }

    // 3. Single UTF-8 character (do not treat multi-char fast typing as Paste;
    // real pastes use bracketed paste `\x1b[200~...\x1b[201~` or Shift+Ins).
    let max_len = bytes.len().min(4);
    for len in 1..=max_len {
        if let Ok(s) = std::str::from_utf8(&bytes[..len]) {
            if let Some(ch) = s.chars().next() {
                return (Some(KeyEvent::Char(ch)), len);
            }
        }
    }
    (None, 1)
}
