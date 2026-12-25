//! A check never works in the folders of the user himself. It knows them from the account database
//! and the number of the user, because the variables of a check can name others.
use super::*;
use std::os::unix::fs::{MetadataExt, symlink};

/// The path with its links followed, also when its last parts are not there yet.
fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        let (dir, name) = (path.parent().unwrap(), path.file_name().unwrap());
        resolved(dir).join(name)
    })
}

/// The home folder of the user and the folder of his sockets.
fn own() -> [PathBuf; 2] {
    let user = fs::metadata("/proc/self").unwrap().uid();
    let entry = Command::new("/usr/bin/getent")
        .args(["passwd", &user.to_string()])
        .output()
        .unwrap();
    let entry = String::from_utf8(entry.stdout).unwrap();
    let home = entry.trim_end().split(':').nth(5).expect("no account");
    [home.into(), format!("/run/user/{user}").into()]
}

/// What a check writes to or speaks to, below a home folder and a folder of sockets.
fn places(home: &Path, run: &Path) -> Vec<PathBuf> {
    let home = [
        "",
        ".config",
        ".config/entaxis",
        ".config/systemd/user",
        ".local/lib/entaxis/agents",
        ".local/state",
        ".local/state/entaxis",
    ]
    .map(|part| home.join(part));
    let run = ["", "systemd", "systemd/private", "bus", "entaxis-model"].map(|part| run.join(part));
    [&home[..], &run].concat()
}

/// The first step of a check. It ends here when one of its folders is the user's own.
pub fn refuse(site: &Site) {
    let [home, session] = own();
    let own: Vec<_> = places(&home, &session)
        .iter()
        .map(|path| resolved(path))
        .collect();
    let mut used = places(&site.base, &site.run);
    used.push(site.config.join("systemd/user"));
    // What the programs of the check really get.
    let given = site.below_manager("/usr/bin/env").output().unwrap();
    for line in String::from_utf8(given.stdout).unwrap().lines() {
        let (name, value) = line.split_once('=').unwrap();
        match name {
            "PATH" => {}
            "HOME" | "XDG_CONFIG_HOME" | "XDG_STATE_HOME" | "XDG_RUNTIME_DIR" => {
                used.push(value.into());
            }
            _ => panic!("refused: the programs of the check would get {name}"),
        }
    }
    for path in used {
        let at = resolved(&path);
        assert!(
            !own.contains(&at),
            "refused: {} is {} of the user",
            path.display(),
            at.display()
        );
    }
    for dir in [&site.base, &site.run] {
        let new = fs::read_dir(dir).unwrap().next().is_none();
        assert!(new, "refused: {} is not new", dir.display());
    }
}

/// Starts the cases with an empty file system at each of the user's own folders. So a check that
/// does not refuse them writes nothing there either.
pub fn cases() -> ExitCode {
    let [home, session] = own().map(|dir| resolved(&dir));
    let done = bound(Path::new("/usr/bin/bwrap"))
        .args(["--die-with-parent", "--dev-bind", "/", "/"])
        .args(["--tmpfs", "/tmp", "--tmpfs"])
        .arg(home)
        .arg("--tmpfs")
        .arg(session)
        .arg("--ro-bind")
        .arg(env::current_exe().unwrap())
        .args(["/tmp/place_check", "--chdir", "/tmp"])
        .args(["/tmp/place_check", "--own-inside"])
        .status()
        .unwrap();
    ExitCode::from(u8::from(!done.success()))
}

fn entries(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        found.push(entry.path());
        if entry.file_type().unwrap().is_dir() {
            entries(&entry.path(), found);
        }
    }
}

pub fn inside() {
    let [home, session] = own();
    for dir in [&home, &session] {
        let empty = fs::read_dir(dir).unwrap().next().is_none();
        assert!(empty, "only `--own` starts this, behind empty file systems");
    }
    let at = |name: &str| Path::new("/tmp").join(name);
    let link = |target: &Path, path: PathBuf| {
        folder(target);
        folder(path.parent().unwrap());
        symlink(target, &path).unwrap();
        path
    };
    // A new folder in which one part leads to the user's own.
    let within = |name: &str, part: &str, target: &Path| {
        link(&target.join(part), at(name).join(part));
        at(name)
    };
    let new = |name: &str| folder(&at(name));
    let none = new("none");
    let cases = [
        ("the home folder", home.clone(), new("run-1")),
        ("a link to it", link(&home, at("home")), new("run-2")),
        (
            "a link to its settings",
            within("base-3", ".config", &home),
            new("run-3"),
        ),
        (
            "a link to its units",
            within("base-4", ".config/systemd/user", &home),
            new("run-4"),
        ),
        (
            "a link to its state",
            within("base-5", ".local/state", &home),
            new("run-5"),
        ),
        ("the folder of the sockets", new("base-6"), session.clone()),
        (
            "a link to the folder of the sockets",
            new("base-7"),
            link(&session, at("run-7")),
        ),
        (
            "a link to the process manager",
            new("base-8"),
            within("run-8", "systemd", &session),
        ),
    ];
    let all = || {
        let mut found = Vec::new();
        for dir in [Path::new("/tmp"), &home, &session] {
            entries(dir, &mut found);
        }
        found.sort();
        found
    };
    let mut wrong = Vec::new();
    for (case, base, run) in &cases {
        let before = all();
        let done = Command::new("/tmp/place_check")
            .env_clear()
            .arg("--inside")
            .args([base, run, &none])
            .args([&none, &none, &none])
            .arg("--installed")
            .args([&none, &none, &none])
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stderr);
        let refused = said.lines().find(|line| line.starts_with("refused: "));
        println!("{case}: {}", refused.unwrap_or("not refused"));
        let refused = refused.is_some_and(|line| line.ends_with(" of the user"));
        let written: Vec<_> = all().into_iter().filter(|p| !before.contains(p)).collect();
        let what = format!("written: {written:?}");
        let seen = [
            ("not refused", refused && !done.status.success()),
            (what.as_str(), written.is_empty()),
        ];
        wrong.extend(parts(case, &seen));
    }
    let right = format!(
        "own: {} ways to the user's own folders were refused, and nothing was written",
        cases.len()
    );
    if let Err(wrong) = verdict(right, "the user's own folders", &wrong) {
        panic!("{wrong}");
    }
}
