use unicode_width::UnicodeWidthChar;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum InputPromptKind {
    EditSecret,
    DirectIp,
    DestFolder,
    AddHostFolder,
    AddHostFile,
}

#[derive(Clone, Debug)]
pub struct InputPrompt {
    pub kind: InputPromptKind,
    pub title: String,
    pub hint: String,
    pub value: String,
    pub cursor_idx: usize,
    pub error: Option<String>,
}

impl InputPrompt {
    pub fn new(kind: InputPromptKind, title: String, hint: String, value: String) -> Self {
        let cursor_idx = value.chars().count();
        Self {
            kind,
            title,
            hint,
            value,
            cursor_idx,
            error: None,
        }
    }

    pub fn insert_char(&mut self, c: char) {
        let mut chars: Vec<char> = self.value.chars().collect();
        if self.cursor_idx > chars.len() {
            self.cursor_idx = chars.len();
        }
        chars.insert(self.cursor_idx, c);
        self.cursor_idx += 1;
        self.value = chars.into_iter().collect();
        self.error = None;
    }

    pub fn insert_str(&mut self, s: &str) {
        let clean: String = s
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        if clean.is_empty() {
            return;
        }
        let mut chars: Vec<char> = self.value.chars().collect();
        if self.cursor_idx > chars.len() {
            self.cursor_idx = chars.len();
        }
        for (i, c) in clean.chars().enumerate() {
            chars.insert(self.cursor_idx + i, c);
        }
        self.cursor_idx += clean.chars().count();
        self.value = chars.into_iter().collect();
        self.error = None;
    }

    pub fn replace_str(&mut self, s: &str) {
        let clean: String = s
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        if clean.is_empty() {
            return;
        }
        self.value = clean;
        self.cursor_idx = self.value.chars().count();
        self.error = None;
    }

    pub fn delete_backspace(&mut self) {
        let mut chars: Vec<char> = self.value.chars().collect();
        if self.cursor_idx > 0 && !chars.is_empty() {
            self.cursor_idx -= 1;
            if self.cursor_idx < chars.len() {
                chars.remove(self.cursor_idx);
            }
            self.value = chars.into_iter().collect();
            self.error = None;
        }
    }

    pub fn delete_current(&mut self) {
        let mut chars: Vec<char> = self.value.chars().collect();
        if self.cursor_idx < chars.len() {
            chars.remove(self.cursor_idx);
            self.value = chars.into_iter().collect();
            self.error = None;
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor_idx > 0 {
            self.cursor_idx -= 1;
        }
    }

    pub fn move_right(&mut self) {
        let len = self.value.chars().count();
        if self.cursor_idx < len {
            self.cursor_idx += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor_idx = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_idx = self.value.chars().count();
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor_idx = 0;
        self.error = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Reset,
    Black,
    White,
    Gray,
    DarkGray,
    Cyan,
    LightCyan,
    Blue,
    DarkBlue,
    Green,
    DarkGreen,
    Yellow,
    Red,
    DarkRed,
    Magenta,
}

impl Color {
    fn fg_ansi(self) -> &'static str {
        match self {
            Color::Reset => "\x1b[39m",
            Color::Black => "\x1b[30m",
            Color::White => "\x1b[97m",
            Color::Gray => "\x1b[37m",
            Color::DarkGray => "\x1b[90m",
            Color::Cyan => "\x1b[36m",
            Color::LightCyan => "\x1b[96m",
            Color::Blue => "\x1b[94m",
            Color::DarkBlue => "\x1b[34m",
            Color::Green => "\x1b[92m",
            Color::DarkGreen => "\x1b[32m",
            Color::Yellow => "\x1b[93m",
            Color::Red => "\x1b[91m",
            Color::DarkRed => "\x1b[31m",
            Color::Magenta => "\x1b[95m",
        }
    }

    fn bg_ansi(self) -> &'static str {
        match self {
            Color::Reset => "\x1b[49m",
            Color::Black => "\x1b[40m",
            Color::White => "\x1b[107m",
            Color::Gray => "\x1b[47m",
            Color::DarkGray => "\x1b[100m",
            Color::Cyan => "\x1b[46m",
            Color::LightCyan => "\x1b[106m",
            Color::Blue => "\x1b[104m",
            Color::DarkBlue => "\x1b[44m",
            Color::Green => "\x1b[102m",
            Color::DarkGreen => "\x1b[42m",
            Color::Yellow => "\x1b[103m",
            Color::Red => "\x1b[101m",
            Color::DarkRed => "\x1b[41m",
            Color::Magenta => "\x1b[105m",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: Color::Gray,
            bg: Color::Reset,
            bold: false,
        }
    }
}

pub struct ScreenBuffer {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Cell>,
}

impl ScreenBuffer {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.max(40);
        let h = height.max(18);
        Self {
            width: w,
            height: h,
            cells: vec![Cell::default(); w * h],
        }
    }

    pub fn set(&mut self, x: usize, y: usize, ch: char, fg: Color, bg: Color, bold: bool) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            self.cells[idx] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, fg: Color, bg: Color) {
        for row in y..y.saturating_add(h).min(self.height) {
            for col in x..x.saturating_add(w).min(self.width) {
                self.set(col, row, ' ', fg, bg, false);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        x: usize,
        y: usize,
        max_w: usize,
        text: &str,
        fg: Color,
        bg: Color,
        bold: bool,
    ) -> usize {
        if y >= self.height || x >= self.width || max_w == 0 {
            return 0;
        }
        let limit = x.saturating_add(max_w).min(self.width);
        let mut col = x;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            let cw = UnicodeWidthChar::width(ch).unwrap_or(1).max(1);
            if col + cw > limit {
                break;
            }
            self.set(col, y, ch, fg, bg, bold);
            if cw == 2 && col + 1 < limit {
                self.set(col + 1, y, '\0', fg, bg, bold);
            }
            col += cw;
        }
        col - x
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_cursor_input(
        &mut self,
        x: usize,
        y: usize,
        max_w: usize,
        prefix: &str,
        text: &str,
        cursor_idx: usize,
        fg: Color,
        bg: Color,
    ) {
        if y >= self.height || x >= self.width || max_w == 0 {
            return;
        }
        let limit = x.saturating_add(max_w).min(self.width);
        let mut col = x;

        // Draw prefix (e.g. "> ")
        for ch in prefix.chars() {
            if col >= limit {
                break;
            }
            self.set(col, y, ch, fg, bg, true);
            col += 1;
        }

        let chars: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
        let total_chars = chars.len();
        let avail_w = limit.saturating_sub(col);
        if avail_w == 0 {
            return;
        }

        // Horizontal scrolling if text exceeds avail_w
        let mut view_start = 0;
        if total_chars >= avail_w && cursor_idx >= avail_w.saturating_sub(2) {
            view_start = cursor_idx.saturating_sub(avail_w.saturating_sub(3));
        }

        let clamped_cursor = cursor_idx.min(total_chars);
        let visible_chars = &chars[view_start..total_chars.min(view_start + avail_w)];

        for (offset, &ch) in visible_chars.iter().enumerate() {
            let abs_idx = view_start + offset;
            if col >= limit {
                break;
            }
            if abs_idx == clamped_cursor {
                // Invert colors on the character under the cursor
                self.set(col, y, ch, bg, fg, true);
            } else {
                self.set(col, y, ch, fg, bg, true);
            }
            col += 1;
        }

        // If cursor is at the end of the text, draw block cursor
        if clamped_cursor == total_chars && col < limit {
            self.set(col, y, '█', fg, bg, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_box(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        title: &str,
        border_fg: Color,
        bg: Color,
    ) {
        if w < 2 || h < 2 || x >= self.width || y >= self.height {
            return;
        }
        self.fill_rect(x, y, w, h, Color::Gray, bg);
        let x2 = (x + w - 1).min(self.width - 1);
        let y2 = (y + h - 1).min(self.height - 1);

        for col in (x + 1)..x2 {
            self.set(col, y, '─', border_fg, bg, false);
            self.set(col, y2, '─', border_fg, bg, false);
        }
        for row in (y + 1)..y2 {
            self.set(x, row, '│', border_fg, bg, false);
            self.set(x2, row, '│', border_fg, bg, false);
        }
        self.set(x, y, '╭', border_fg, bg, false);
        self.set(x2, y, '╮', border_fg, bg, false);
        self.set(x, y2, '╰', border_fg, bg, false);
        self.set(x2, y2, '╯', border_fg, bg, false);

        if !title.is_empty() && w > 6 {
            let formatted = format!(" {} ", title);
            self.draw_text(
                x + 2,
                y,
                w.saturating_sub(4),
                &formatted,
                Color::White,
                bg,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_gauge(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        ratio: f32,
        label: &str,
        fill_fg: Color,
        bg: Color,
    ) {
        if w == 0 || y >= self.height {
            return;
        }
        let clamped = ratio.clamp(0.0, 1.0);
        let filled = ((w as f32) * clamped).round() as usize;
        for i in 0..w {
            let col = x + i;
            if col >= self.width {
                break;
            }
            if i < filled {
                self.set(col, y, '█', fill_fg, bg, false);
            } else {
                self.set(col, y, '░', Color::DarkGray, bg, false);
            }
        }
        if !label.is_empty() && w > label.len() + 2 {
            let start = x + (w.saturating_sub(label.len())) / 2;
            self.draw_text(
                start,
                y,
                label.len(),
                label,
                Color::White,
                Color::DarkBlue,
                true,
            );
        }
    }

    pub fn to_ansi_frame(&self) -> String {
        let mut out = String::with_capacity(self.width * self.height * 2 + 256);
        out.push_str("\x1b[H");
        let mut cur_fg = Color::Reset;
        let mut cur_bg = Color::Reset;
        let mut cur_bold = false;
        out.push_str("\x1b[0m");

        for y in 0..self.height {
            if y > 0 {
                out.push_str("\r\n");
            }
            for x in 0..self.width {
                let cell = self.cells[y * self.width + x];
                if cell.ch == '\0' {
                    continue;
                }
                if cell.bold != cur_bold {
                    if cell.bold {
                        out.push_str("\x1b[1m");
                    } else {
                        out.push_str("\x1b[22m");
                    }
                    cur_bold = cell.bold;
                }
                if cell.fg != cur_fg {
                    out.push_str(cell.fg.fg_ansi());
                    cur_fg = cell.fg;
                }
                if cell.bg != cur_bg {
                    out.push_str(cell.bg.bg_ansi());
                    cur_bg = cell.bg;
                }
                out.push(cell.ch);
            }
        }
        out.push_str("\x1b[0m");
        out
    }

    pub fn to_plain_text(&self) -> String {
        let mut lines = Vec::with_capacity(self.height);
        for y in 0..self.height {
            let mut line = String::with_capacity(self.width);
            for x in 0..self.width {
                let ch = self.cells[y * self.width + x].ch;
                if ch != '\0' {
                    line.push(ch);
                }
            }
            lines.push(line.trim_end().to_string());
        }
        lines.join("\n")
    }
}
