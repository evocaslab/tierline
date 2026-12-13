//! The machine's load and CPU count, read for `load-fair`.

use std::process::Command;

/// `"<load> <cpus>"`, read instead of the machine's: for tests.
const FAKE: &str = "TIERLINE_LOAD";

/// The 1-minute load of a `/proc/loadavg` line, or of `sysctl -n vm.loadavg` (`{ 1.0 2.0 3.0 }`).
fn one_minute(text: &str) -> Option<f64> {
    text.split_whitespace()
        .find(|word| *word != "{")
        .and_then(|word| word.parse().ok())
        .filter(|load: &f64| load.is_finite())
}

/// The CPUs of the machine, not of this process's quota: the load counts the whole machine.
fn cpus() -> Option<f64> {
    let online = std::fs::read_to_string("/proc/stat").ok().map(|stat| {
        stat.lines()
            .filter_map(|line| line.strip_prefix("cpu"))
            .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            .count()
    });
    let count = online
        .filter(|&count| count > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(Into::into))?;
    u32::try_from(count).ok().map(f64::from)
}

/// (load, CPUs) now, `None` when this system does not say.
pub(crate) fn read() -> Option<(f64, f64)> {
    if let Ok(fake) = std::env::var(FAKE) {
        let (load, cpus) = fake.split_once(' ')?;
        return one_minute(load).zip(cpus.trim().parse().ok());
    }
    let text = std::fs::read_to_string("/proc/loadavg").ok().or_else(|| {
        let done = Command::new("sysctl")
            .args(["-n", "vm.loadavg"])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&done.stdout).into_owned())
    })?;
    one_minute(&text).zip(cpus())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_load_of_both_formats_is_read() {
        assert_eq!(one_minute("1.50 2.00 3.00 2/900 77\n"), Some(1.5));
        assert_eq!(one_minute("{ 4.25 2.00 3.00 }\n"), Some(4.25));
        assert_eq!(one_minute(""), None);
        assert_eq!(one_minute("nan 1 1"), None);
    }
}
