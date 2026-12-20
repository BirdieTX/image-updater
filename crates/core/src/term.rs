//! Terminal for details submenu.
//!
//! bootc draws its progress bars only when its output is a terminal. The
//! helper runs bootc in a pseudo-terminal and gives the bytes to [`Screen`].
//! `Screen` follows the cursor movements that progress bars use (carriage
//! return, cursor up, erase line) and splits the output into two parts:
//!
//! * **committed lines**: lines that are far enough above the cursor that the
//!   program will not draw them again. They go to Details as normal lines.
//! * **live lines**: the last few lines, which the program can still change
//!   (the progress bars). The frontends show them in a separate area and
//!   replace them each time.
//!
//! Colors and other escape codes are removed.

/// How many lines above the cursor stay "live". Progress bar libraries move
/// the cursor up only by the number of bars (bootc draws 2).
pub const LIVE_LINES: usize = 4;

#[derive(Default)]
pub struct Screen {
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
    /// Lines before this index were already given out as committed lines.
    base: usize,
    state: State,
    params: String,
    utf8: Vec<u8>,
}

#[derive(Default, PartialEq)]
enum State {
    #[default]
    Text,
    Escape,
    Csi,
    /// Operating system command (for example a window title). Ends with BEL or ESC \.
    Osc,
    OscEscape,
}

impl Screen {
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes output bytes. Incomplete UTF-8 at the end is kept for the next call.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.utf8.extend_from_slice(bytes);
        let buffer = std::mem::take(&mut self.utf8);
        let (text, rest) = match std::str::from_utf8(&buffer) {
            Ok(text) => (text.to_string(), &[][..]),
            Err(e) if e.error_len().is_none() => {
                // Incomplete character at the end: keep it.
                let valid = e.valid_up_to();
                (String::from_utf8_lossy(&buffer[..valid]).into_owned(), &buffer[valid..])
            }
            Err(_) => (String::from_utf8_lossy(&buffer).into_owned(), &[][..]),
        };
        self.utf8 = rest.to_vec();
        for c in text.chars() {
            self.char(c);
        }
    }

    fn char(&mut self, c: char) {
        match self.state {
            State::Text => match c {
                '\x1b' => self.state = State::Escape,
                '\n' => {
                    self.row += 1;
                    self.col = 0;
                }
                '\r' => self.col = 0,
                '\x08' => self.col = self.col.saturating_sub(1),
                '\t' => self.col = (self.col / 8 + 1) * 8,
                c if c.is_control() => {}
                c => self.put(c),
            },
            State::Escape => {
                self.state = match c {
                    '[' => {
                        self.params.clear();
                        State::Csi
                    }
                    ']' => State::Osc,
                    _ => State::Text,
                }
            }
            State::Csi => {
                if c.is_ascii_digit() || c == ';' || c == '?' {
                    self.params.push(c);
                } else {
                    self.csi(c);
                    self.state = State::Text;
                }
            }
            State::Osc => match c {
                '\x07' => self.state = State::Text,
                '\x1b' => self.state = State::OscEscape,
                _ => {}
            },
            State::OscEscape => self.state = State::Text,
        }
    }

    fn csi(&mut self, command: char) {
        let private = self.params.starts_with('?');
        let first = self.params.trim_start_matches('?').split(';').next().unwrap_or("");
        let n: usize = first.parse().unwrap_or(0);
        let count = n.max(1);
        if private {
            return; // For example "hide cursor": no effect on the text.
        }
        match command {
            'A' => self.row = self.row.saturating_sub(count).max(self.base),
            'B' => self.row += count,
            'E' => {
                self.row += count;
                self.col = 0;
            }
            'F' => {
                self.row = self.row.saturating_sub(count).max(self.base);
                self.col = 0;
            }
            'G' => self.col = count - 1,
            'K' => {
                let col = self.col;
                let line = self.line();
                match n {
                    0 => line.truncate(col),
                    1 => line.iter_mut().take(col + 1).for_each(|c| *c = ' '),
                    _ => line.clear(),
                }
            }
            'J' => match n {
                0 => {
                    let col = self.col;
                    self.line().truncate(col);
                    self.lines.truncate(self.row + 1);
                }
                _ => {
                    self.lines.truncate(self.base);
                    self.row = self.base;
                    self.col = 0;
                }
            },
            _ => {} // Colors ('m') and other commands: ignore.
        }
    }

    fn line(&mut self) -> &mut Vec<char> {
        while self.lines.len() <= self.row {
            self.lines.push(Vec::new());
        }
        &mut self.lines[self.row]
    }

    fn put(&mut self, c: char) {
        let col = self.col;
        let line = self.line();
        while line.len() < col {
            line.push(' ');
        }
        if col < line.len() {
            line[col] = c;
        } else {
            line.push(c);
        }
        self.col += 1;
    }

    fn text(line: &[char]) -> String {
        line.iter().collect::<String>().trim_end().to_string()
    }

    /// Gives the lines that are more than `LIVE_LINES` above the cursor.
    /// Each line is given only once.
    pub fn take_committed(&mut self) -> Vec<String> {
        let end = self.row.saturating_sub(LIVE_LINES).min(self.lines.len());
        if end <= self.base {
            return Vec::new();
        }
        let out = self.lines[self.base..end].iter().map(|l| Self::text(l)).collect();
        self.base = end;
        out
    }

    /// The lines that the program can still change, without empty lines at the end.
    pub fn live(&self) -> Vec<String> {
        let mut out: Vec<String> =
            self.lines.get(self.base..).unwrap_or(&[]).iter().map(|l| Self::text(l)).collect();
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }

    /// Call when the program stopped: gives all remaining lines.
    pub fn finish(&mut self) -> Vec<String> {
        let out = self.live();
        self.base = self.lines.len();
        self.row = self.row.max(self.base);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_carriage_return() {
        let mut s = Screen::new();
        s.feed(b"\x1b[32mgreen\x1b[0m text\r\nloading 10%\rloading 50%");
        assert_eq!(s.live(), ["green text", "loading 50%"]);
    }

    #[test]
    fn two_bars_redrawn_in_place() {
        // The way indicatif redraws a MultiProgress with two bars.
        let mut s = Screen::new();
        s.feed(b"layers already present: 67; layers needed: 44 (3.0 GB)\r\n");
        s.feed(b"\x1b[?25lFetching layers ##----- 1/44\r\n \xe2\x94\x94 Fetching ##--- 10 MiB/70 MiB");
        for i in 2..=9 {
            let frame = format!(
                "\r\x1b[2K\x1b[1A\r\x1b[2KFetching layers ####--- {i}/44\r\n \u{2514} Fetching ####- {i}0 MiB/70 MiB"
            );
            s.feed(frame.as_bytes());
        }
        assert!(s.take_committed().is_empty(), "nothing is far enough above the cursor yet");
        assert_eq!(
            s.live(),
            [
                "layers already present: 67; layers needed: 44 (3.0 GB)",
                "Fetching layers ####--- 9/44",
                " \u{2514} Fetching ####- 90 MiB/70 MiB",
            ]
        );

        // The bars are cleared and a summary line is printed.
        s.feed(b"\r\x1b[2K\x1b[1A\r\x1b[2KFetched layers: 2.79 GiB in 4 minutes (11.60 MiB/s)\r\n");
        s.feed(b"Queued for next boot: ghcr.io/x/y:latest\r\n");
        assert_eq!(
            s.finish(),
            [
                "layers already present: 67; layers needed: 44 (3.0 GB)",
                "Fetched layers: 2.79 GiB in 4 minutes (11.60 MiB/s)",
                "Queued for next boot: ghcr.io/x/y:latest",
            ]
        );
        assert!(s.live().is_empty());
    }

    #[test]
    fn lines_far_above_the_cursor_are_committed_once() {
        let mut s = Screen::new();
        for i in 0..10 {
            s.feed(format!("line {i}\r\n").as_bytes());
        }
        let first = s.take_committed();
        assert_eq!(first, ["line 0", "line 1", "line 2", "line 3", "line 4", "line 5"]);
        assert!(s.take_committed().is_empty());
        assert_eq!(s.finish(), ["line 6", "line 7", "line 8", "line 9"]);
    }

    #[test]
    fn split_utf8_character() {
        let mut s = Screen::new();
        let bar = "\u{2588}".as_bytes(); // 3 bytes
        s.feed(&bar[..1]);
        s.feed(&bar[1..]);
        assert_eq!(s.live(), ["\u{2588}"]);
    }
}
