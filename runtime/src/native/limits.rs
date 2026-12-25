//! The limits of the unit that a worker runs in, as the kernel holds them. The
//! rule is in `runtime/native/place.spec`. This file reads the numbers.
use super::{Result, live::*, protocol::client};
use std::{fs, path::Path};

/// Whether the control group of this process holds its limits. A limit that
/// nobody can read does not hold.
pub fn held() -> Result<bool> {
    let own = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let group = own.trim().strip_prefix("0::/").unwrap_or("no-such-group");
    held_in(&Path::new("/sys/fs/cgroup").join(group))
}

fn held_in(group: &Path) -> Result<bool> {
    let read = |name: &str| fs::read_to_string(group.join(name)).unwrap_or_default();
    // `max` is no number, and a controller that is not there has no file.
    let number = |text: &str| text.trim().parse().map_or_else(|_| none(), V2_Int);
    let cpu = read("cpu.max");
    let (quota, period) = cpu.trim().split_once(' ').unwrap_or_default();
    let limits = record(
        "live::UnitLimits",
        &[
            ("memory", number(&read("memory.max"))),
            ("swap", number(&read("memory.swap.max"))),
            ("quota", number(quota)),
            ("period", number(period)),
            ("processes", number(&read("pids.max"))),
        ],
    );
    let mut answer = client("held", &[("limits", limits)])?;
    decode(
        &answer
            .remove(b"returns".as_slice())
            .ok_or("missing-answer")?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [(&str, &str); 4] = [
        ("memory.max", "8589934592\n"),
        ("memory.swap.max", "0\n"),
        ("cpu.max", "400000 100000\n"),
        ("pids.max", "2048\n"),
    ];

    /// The files of a control group, one of them with another text or not there.
    fn with(name: &str, text: Option<&str>) -> bool {
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        for (file, installed) in FILES {
            let text = if file == name { text } else { Some(installed) };
            if let Some(text) = text {
                fs::write(dir.path().join(file), text).unwrap();
            }
        }
        held_in(dir.path()).unwrap()
    }

    #[test]
    fn the_installed_limits_and_lower_ones_hold() {
        assert!(with("", None));
        assert!(with("memory.max", Some("67108864\n")));
        assert!(with("cpu.max", Some("50000 100000\n")));
    }

    #[test]
    fn a_limit_too_high_or_not_there_does_not_hold() {
        for (file, text) in [
            ("memory.max", "17179869184\n"),
            ("memory.swap.max", "4096\n"),
            ("cpu.max", "800000 100000\n"),
            ("pids.max", "4096\n"),
        ] {
            assert!(!with(file, Some(text)), "{file} {text}");
        }
        for (file, _) in FILES {
            for text in [None, Some(""), Some("max\n"), Some("max 100000\n")] {
                assert!(!with(file, text), "{file} {text:?}");
            }
        }
    }
}
