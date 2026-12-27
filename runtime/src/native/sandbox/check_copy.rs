//! A check runs in a bounded copy of the project, with a small environment and
//! behind bwrap. The original project and the person's secrets stay out of its
//! reach.
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};
use tempfile::TempDir;

pub(super) const MAX_COPY_ENTRIES: usize = 25_000;
pub(super) const MAX_COPY_BYTES: u64 = 512 * 1024 * 1024;

/// The only variables a check gets by name. Everything else, above all keys and
/// tokens, stays with the app.
const KEPT: [&str; 16] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TERM",
    "TZ",
    "TMPDIR",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOMODCACHE",
    "GOCACHE",
    "SLOT_JOB",
];

/// Folders that a check builds or fetches for itself.
const SKIPPED_NAMES: [&str; 2] = [".git", "node_modules"];
const SKIPPED_PATHS: [&str; 5] = [
    "runtime/target",
    "target/debug",
    "target/release",
    "target/spec-tool",
    "target/catalog",
];

/// Folders of the person that a check never sees, also behind `--ro-bind / /`.
const MASKED_HOME: [&str; 8] = [
    ".ssh",
    ".gnupg",
    ".aws",
    ".config/entaxis",
    ".local/share/entaxis/agents",
    ".config/gh",
    ".kube",
    ".docker",
];

/// Secret files of the person that a check sees as an empty device.
const MASKED_HOME_FILES: [&str; 4] = [
    ".netrc",
    ".git-credentials",
    ".cargo/credentials",
    ".cargo/credentials.toml",
];

/// Keep only the variables that a check may know.
pub(super) fn filter_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter().filter(|(key, _)| kept(key)).collect()
}

fn kept(key: &OsStr) -> bool {
    let Some(key) = key.to_str() else {
        return false;
    };
    KEPT.contains(&key) || key.starts_with("LC_") || key.starts_with("NIX_")
}

/// The environment of a check, read from the app's own.
pub(super) fn check_env() -> Vec<(OsString, OsString)> {
    filter_env(env::vars_os())
}

/// A copy of the project to check, inside a private folder.
pub(super) fn stage_check_copy(workspace: &Path) -> Result<TempDir, String> {
    stage_check_copy_bounded(workspace, MAX_COPY_ENTRIES, MAX_COPY_BYTES)
}

/// The same copy with bounds of its own, so that a test can reach them.
pub(super) fn stage_check_copy_bounded(
    workspace: &Path,
    max_entries: usize,
    max_bytes: u64,
) -> Result<TempDir, String> {
    let copy = tempfile::Builder::new()
        .prefix("entaxis-check-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .map_err(|_| "no copy of the project could be made for a check".to_owned())?;
    let mut budget = Budget {
        entries: 0,
        bytes: 0,
        max_entries,
        max_bytes,
    };
    copy_tree(workspace, copy.path(), Path::new(""), &mut budget)?;
    Ok(copy)
}

struct Budget {
    entries: usize,
    bytes: u64,
    max_entries: usize,
    max_bytes: u64,
}

fn copy_tree(source: &Path, target: &Path, rel: &Path, budget: &mut Budget) -> Result<(), String> {
    let listed = fs::read_dir(source)
        .map_err(|_| format!("the folder `{}` could not be read for a check", shown(rel)))?;
    for entry in listed {
        let entry = entry
            .map_err(|_| format!("the folder `{}` could not be read for a check", shown(rel)))?;
        let name = entry.file_name();
        let inner = rel.join(&name);
        if skipped(&inner) {
            continue;
        }
        let from = entry.path();
        let to = target.join(&name);
        let metadata = fs::symlink_metadata(&from)
            .map_err(|_| format!("`{}` could not be read for a check", shown(&inner)))?;
        let kind = metadata.file_type();
        if kind.is_dir() {
            account(budget, 0, &inner)?;
            fs::create_dir_all(&to)
                .map_err(|_| format!("`{}` could not be copied for a check", shown(&inner)))?;
            copy_tree(&from, &to, &inner, budget)?;
        } else if kind.is_file() {
            account(budget, metadata.len(), &inner)?;
            fs::copy(&from, &to)
                .map_err(|_| format!("`{}` could not be copied for a check", shown(&inner)))?;
            let mode = metadata.permissions().mode() & 0o777;
            fs::set_permissions(&to, fs::Permissions::from_mode(mode))
                .map_err(|_| format!("`{}` could not be copied for a check", shown(&inner)))?;
        } else if kind.is_symlink() {
            account(budget, 0, &inner)?;
            let link = fs::read_link(&from)
                .map_err(|_| format!("`{}` could not be copied for a check", shown(&inner)))?;
            symlink(&link, &to)
                .map_err(|_| format!("`{}` could not be copied for a check", shown(&inner)))?;
        }
        // Sockets, FIFOs and devices are left out.
    }
    Ok(())
}

fn shown(rel: &Path) -> String {
    if rel.as_os_str().is_empty() {
        ".".to_owned()
    } else {
        rel.display().to_string()
    }
}

fn skipped(rel: &Path) -> bool {
    let name = rel.file_name().and_then(OsStr::to_str);
    if name.is_some_and(|name| SKIPPED_NAMES.contains(&name)) {
        return true;
    }
    SKIPPED_PATHS.iter().any(|path| rel == Path::new(path))
}

fn account(budget: &mut Budget, bytes: u64, rel: &Path) -> Result<(), String> {
    budget.entries += 1;
    budget.bytes += bytes;
    if budget.entries > budget.max_entries {
        return Err(format!(
            "the project is too large to copy for a check: more than {} entries (`{}`)",
            budget.max_entries,
            shown(rel)
        ));
    }
    if budget.bytes > budget.max_bytes {
        return Err(format!(
            "the project is too large to copy for a check: more than {} bytes (`{}`)",
            budget.max_bytes,
            shown(rel)
        ));
    }
    Ok(())
}

/// The words that confine a check: the host read-only, an empty `/tmp`, the
/// person's secrets masked and the copy bound over the project.
pub(super) fn check_bwrap_argv(
    workspace: &Path,
    copy: &Path,
    home: Option<&Path>,
    inner: &[String],
) -> Vec<String> {
    let mut argv = vec!["/usr/bin/bwrap".to_owned()];
    argv.extend(
        [
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--die-with-parent",
            "--unshare-net",
            "--unshare-pid",
            "--cap-drop",
            "ALL",
        ]
        .map(String::from),
    );
    if let Some(home) = home {
        for sub in MASKED_HOME {
            let hidden = home.join(sub);
            if fs::symlink_metadata(&hidden).is_ok() {
                argv.extend([
                    "--tmpfs".to_owned(),
                    hidden.to_string_lossy().into_owned(),
                ]);
            }
        }
        for sub in MASKED_HOME_FILES {
            let hidden = home.join(sub);
            if fs::symlink_metadata(&hidden).is_ok() {
                argv.extend([
                    "--ro-bind".to_owned(),
                    "/dev/null".to_owned(),
                    hidden.to_string_lossy().into_owned(),
                ]);
            }
        }
    }
    let at = workspace.to_string_lossy().into_owned();
    argv.extend([
        "--bind".to_owned(),
        copy.to_string_lossy().into_owned(),
        at.clone(),
    ]);
    for tool in ["target/spec-tool", "target/catalog"] {
        let path = workspace.join(tool);
        if fs::symlink_metadata(&path).is_ok() {
            let path = path.to_string_lossy().into_owned();
            argv.extend(["--ro-bind".to_owned(), path.clone(), path]);
        }
    }
    argv.extend(["--chdir".to_owned(), at, "--".to_owned()]);
    argv.extend(inner.iter().cloned());
    argv
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::MetadataExt, process::Command};

    fn temp() -> TempDir {
        tempfile::tempdir_in(env::current_dir().unwrap()).unwrap()
    }

    fn var(name: &str, value: &str) -> (OsString, OsString) {
        (OsString::from(name), OsString::from(value))
    }

    #[test]
    fn filter_env_keeps_only_what_a_check_may_know() {
        let vars = [
            var("PATH", "/usr/bin"),
            var("HOME", "/home/a"),
            var("LC_ALL", "C"),
            var("NIX_PATH", "/nix"),
            var("SLOT_JOB", "job-1"),
            var("OPENROUTER_API_KEY", "sk-secret"),
            var("AWS_SECRET_ACCESS_KEY", "aws"),
            var("SSH_AUTH_SOCK", "/run/user/1/ssh"),
            var("AGENTS_ROUTES", "routes"),
            var("GITHUB_TOKEN", "ghp"),
            var("DB_PASSWORD", "pw"),
        ];
        let kept: Vec<_> = filter_env(vars)
            .into_iter()
            .map(|(key, _)| key.into_string().unwrap())
            .collect();
        assert_eq!(kept, ["PATH", "HOME", "LC_ALL", "NIX_PATH", "SLOT_JOB"]);
        for (key, _) in check_env() {
            let key = key.to_string_lossy().into_owned();
            let known = KEPT.contains(&key.as_str())
                || key.starts_with("LC_")
                || key.starts_with("NIX_");
            assert!(known, "{key} would reach a check");
        }
    }

    #[test]
    fn a_check_copy_skips_the_heavy_and_keeps_links() {
        let base = temp();
        let project = base.path().join("project");
        for dir in [".git", "node_modules/pkg", "target/debug", "src"] {
            fs::create_dir_all(project.join(dir)).unwrap();
        }
        fs::write(project.join(".git/HEAD"), "ref").unwrap();
        fs::write(project.join("node_modules/pkg/a.js"), "x").unwrap();
        fs::write(project.join("target/debug/x"), "x").unwrap();
        fs::write(project.join("src/a.txt"), "text\n").unwrap();
        let mode = fs::Permissions::from_mode(0o640);
        fs::set_permissions(project.join("src/a.txt"), mode).unwrap();
        let outside = base.path().join("outside.txt");
        fs::write(&outside, "outside\n").unwrap();
        symlink(&outside, project.join("src/link")).unwrap();

        let copy = stage_check_copy(&project).unwrap();
        let at = copy.path();
        for gone in [".git", "node_modules", "target/debug", "outside.txt"] {
            assert!(!at.join(gone).exists(), "{gone}");
        }
        assert_eq!(fs::read_to_string(at.join("src/a.txt")).unwrap(), "text\n");
        let copied = fs::metadata(at.join("src/a.txt")).unwrap().mode() & 0o777;
        assert_eq!(copied, 0o640);
        let link = fs::symlink_metadata(at.join("src/link")).unwrap();
        assert!(link.file_type().is_symlink());
        assert_eq!(fs::read_link(at.join("src/link")).unwrap(), outside);
        assert_eq!(fs::metadata(at).unwrap().mode() & 0o777, 0o700);

        let err = stage_check_copy_bounded(&project, 1, MAX_COPY_BYTES).unwrap_err();
        assert!(err.contains("more than 1 entries"), "{err}");
        let err = stage_check_copy_bounded(&project, MAX_COPY_ENTRIES, 3).unwrap_err();
        assert!(err.contains("more than 3 bytes"), "{err}");
    }

    #[test]
    fn the_argv_masks_the_secrets_of_a_home() {
        let base = temp();
        let project = base.path().join("project");
        fs::create_dir_all(project.join("target/spec-tool")).unwrap();
        fs::create_dir_all(project.join("target/catalog")).unwrap();
        let copy = base.path().join("copy");
        fs::create_dir_all(&copy).unwrap();
        let home = base.path().join("home");
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::create_dir_all(home.join(".aws")).unwrap();
        fs::create_dir_all(home.join(".cargo")).unwrap();
        fs::write(home.join(".netrc"), "machine example login a password b\n").unwrap();
        fs::write(home.join(".cargo/credentials.toml"), "token = \"secret\"\n").unwrap();
        let inner = ["task".to_owned(), "test".to_owned()];
        let argv = check_bwrap_argv(&project, &copy, Some(&home), &inner);
        assert_eq!(argv[0], "/usr/bin/bwrap");
        let text = argv.join(" ");
        for word in [
            "--ro-bind / /",
            "--dev /dev",
            "--proc /proc",
            "--tmpfs /tmp",
            "--die-with-parent",
            "--unshare-net",
            "--unshare-pid",
            "--cap-drop ALL",
        ] {
            assert!(text.contains(word), "{word}: {text}");
        }
        for hidden in [".ssh", ".aws"] {
            let path = home.join(hidden);
            let line = format!("--tmpfs {}", path.display());
            assert!(text.contains(&line), "{line}: {text}");
        }
        assert!(!text.contains(".config/entaxis"), "{text}");
        for masked in [".netrc", ".cargo/credentials.toml"] {
            let line = format!("--ro-bind /dev/null {}", home.join(masked).display());
            assert!(text.contains(&line), "{line}: {text}");
        }
        assert!(!text.contains(".git-credentials"), "{text}");
        let spec = project.join("target/spec-tool");
        let line = format!("--ro-bind {0} {0}", spec.display());
        assert!(text.contains(&line), "{line}: {text}");
        let bind = format!("--bind {} {}", copy.display(), project.display());
        assert!(text.contains(&bind), "{bind}: {text}");
        let end = format!("--chdir {} -- task test", project.display());
        assert!(text.ends_with(&end), "{end}: {text}");
        let none = check_bwrap_argv(&project, &copy, None, &inner);
        assert!(!none.join(" ").contains(".ssh"));
    }

    #[test]
    fn bwrap_isolates_the_original_project_and_the_home() {
        assert!(Path::new("/usr/bin/bwrap").is_file());
        let base = temp();
        let project = base.path().join("project");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("file.txt"), "old\n").unwrap();
        let home = base.path().join("home");
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::write(home.join(".ssh/id"), "secret\n").unwrap();
        let copy = stage_check_copy(&project).unwrap();
        let secret = home.join(".ssh");
        let script = format!(
            "printf 'new\\n' > file.txt && ls -A '{0}' && ! test -e '{0}/id' && ! test -e /proc/{1}",
            secret.display(),
            std::process::id()
        );
        let inner = vec!["/bin/sh".to_owned(), "-c".to_owned(), script];
        let argv = check_bwrap_argv(&project, copy.path(), Some(&home), &inner);
        let done = Command::new(&argv[0]).args(&argv[1..]).output().unwrap();
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{err}");
        assert_eq!(String::from_utf8_lossy(&done.stdout), "", "{err}");
        let kept = fs::read_to_string(project.join("file.txt")).unwrap();
        assert_eq!(kept, "old\n");
        let changed = fs::read_to_string(copy.path().join("file.txt")).unwrap();
        assert_eq!(changed, "new\n");
        let still = fs::read_to_string(secret.join("id")).unwrap();
        assert_eq!(still, "secret\n");
    }
}
