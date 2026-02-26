#![allow(dead_code)]

use std::io::{self, Write};
use std::sync::Mutex;

const C_RESET: &str = "\x1b[0m";
const C_BOLD: &str = "\x1b[1m";
const C_DIM: &str = "\x1b[2m";
const C_GREEN: &str = "\x1b[32m";
const C_YELLOW: &str = "\x1b[33m";
const C_CYAN: &str = "\x1b[36m";
const C_RED: &str = "\x1b[31m";

pub fn is_tty() -> bool {
    atty::is(atty::Stream::Stderr)
}

pub struct Renderer {
    tty: bool,
    last_prog: Mutex<String>,
}

impl Renderer {
    pub fn new(tty: bool) -> Self {
        Self {
            tty,
            last_prog: Mutex::new(String::new()),
        }
    }

    fn clear_progress(&self) {
        let mut last = self.last_prog.lock().unwrap();
        if !last.is_empty() {
            let len = last.len() + 2;
            eprint!("\r{}\r", " ".repeat(len));
            last.clear();
        }
    }

    pub fn banner(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("\n  {}{}{}{}", C_CYAN, C_BOLD, v, C_RESET);
        } else {
            eprintln!("\n  {}", v);
        }
    }

    pub fn header(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("\n{}{}  ▸ {}{}", C_CYAN, C_BOLD, v, C_RESET);
        } else {
            eprintln!("\n  > {}", v);
        }
    }

    pub fn info(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("  {}{}[+]{} {}", C_GREEN, C_BOLD, C_RESET, v);
        } else {
            eprintln!("  [+] {}", v);
        }
    }

    pub fn warn(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("  {}{}[!]{} {}", C_YELLOW, C_BOLD, C_RESET, v);
        } else {
            eprintln!("  [!] {}", v);
        }
    }

    pub fn result(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("  {}{}    ➜  {}{}", C_GREEN, C_BOLD, v, C_RESET);
        } else {
            eprintln!("      -> {}", v);
        }
    }

    pub fn kv(&self, key: &str, val: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!(
                "  {}{}{}:{}{} {}",
                C_DIM,
                C_BOLD,
                format!("{:<17}", key),
                C_RESET,
                "",
                val
            );
        } else {
            eprintln!("  {:<18} {}", format!("{}:", key), val);
        }
    }

    pub fn line(&self) {
        self.clear_progress();
        if self.tty {
            eprintln!(
                "{}{}{}",
                C_DIM,
                "─".repeat(60),
                C_RESET
            );
        } else {
            eprintln!("  {}", "-".repeat(56));
        }
    }

    pub fn progress(&self, label: &str, value: &str) {
        if self.tty {
            let line = format!(
                "  {}[{}] {}{}",
                C_DIM, label, value, C_RESET
            );
            eprint!("\r{}", line);
            let _ = io::stderr().flush();
            *self.last_prog.lock().unwrap() = line;
        } else {
            eprintln!("  [{}] {}", label, value);
        }
    }

    pub fn fatal(&self, v: &str) {
        self.clear_progress();
        if self.tty {
            eprintln!("  {}{}[✗]{} {}", C_RED, C_BOLD, C_RESET, v);
        } else {
            eprintln!("  [X] {}", v);
        }
    }
}
