//! Number and size formatting for the window.
//!
//! The Svelte UI grouped thousands with a narrow no-break space; the port keeps
//! the same output so screenshots of both windows can be compared directly.

/// `193891` -> `193 891`
pub fn num(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    if value < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// `3670016` -> `3.5 МБ`
pub fn bytes(value: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let v = value as f64;
    if v >= MB {
        format!("{:.1} МБ", v / MB)
    } else if v >= KB {
        format!("{:.0} КБ", v / KB)
    } else {
        format!("{value} Б")
    }
}

/// Unix seconds of the event -> `16:45` in the local zone of the machine.
///
/// No chrono dependency: the window only needs hours and minutes, and a fixed
/// offset is wrong across DST, so the offset is read from the OS once.
pub fn clock(unix: u64) -> String {
    let offset = local_offset_secs();
    let secs = (unix as i64 + offset).max(0) as u64;
    let day = secs % 86_400;
    format!("{:02}:{:02}", day / 3600, (day % 3600) / 60)
}

/// `4 мин назад`, `2 ч назад`, `только что`.
pub fn ago(unix: u64) -> String {
    let now = wowrealmpulse_core::state::now_unix();
    if unix == 0 {
        return "неизвестно".to_string();
    }
    let diff = now.saturating_sub(unix);
    match diff {
        0..=59 => "только что".to_string(),
        60..=3599 => format!("{} мин назад", diff / 60),
        3600..=86_399 => format!("{} ч назад", diff / 3600),
        _ => format!("{} дн назад", diff / 86_400),
    }
}

fn local_offset_secs() -> i64 {
    // `date +%z` is the only stdlib-free way to ask the OS for the current
    // offset; a wrong answer here only shifts the clock label.
    std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|raw| {
            let raw = raw.trim().to_string();
            if raw.len() < 5 {
                return None;
            }
            let sign = if raw.starts_with('-') { -1 } else { 1 };
            let hours: i64 = raw[1..3].parse().ok()?;
            let minutes: i64 = raw[3..5].parse().ok()?;
            Some(sign * (hours * 3600 + minutes * 60))
        })
        .unwrap_or(0)
}
