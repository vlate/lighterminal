//! Pure helpers for terminal command blocks: duration formatting and rerunning a
//! command line through the shell.

use winc_pty::input;
use winc_pty::protocol::Modes;

/// Returns the bytes to send to the shell to rerun `text`.
///
/// Ctrl-U clears anything typed after the prompt, the command is pasted (so bracketed
/// paste keeps multi-line commands intact), and Enter executes it.
pub fn rerun_bytes(text: &str, modes: Modes) -> Vec<u8> {
    let mut bytes = vec![0x15];
    input::paste(text, modes, &mut bytes);
    bytes.push(b'\r');
    bytes
}

/// Formats a duration in milliseconds as `0.8 s`, `12.4 s`, `3 min 5 s`, or `1 h 2 min`.
pub fn format_duration(ms: u32) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{:.1} s", f64::from(ms) / 1000.0)
    } else if s < 3600 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{} h {} min", s / 3600, s / 60 % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_uses_seconds_minutes_and_hours() {
        assert_eq!(format_duration(850), "0.8 s");
        assert_eq!(format_duration(12_400), "12.4 s");
        assert_eq!(format_duration(185_000), "3 min 5 s");
        assert_eq!(format_duration(3_720_000), "1 h 2 min");
    }
}
