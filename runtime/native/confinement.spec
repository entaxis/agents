systems 2

package live;

/// Confinement, secret masking and check sandbox rules, as the check copy
/// and the bwrap argv builder read them.
extend system ModelClient {
    /// The only variables a check may see: a short list by name, and the
    /// locale and Nix settings. Everything else, above all keys and tokens,
    /// stays with the app.
    query checkEnvAllowed(name: String) -> Bool {
        contains([
            "PATH", "HOME", "USER", "LOGNAME", "LANG", "TERM", "TZ", "TMPDIR",
            "XDG_CACHE_HOME", "XDG_DATA_HOME", "CARGO_HOME", "RUSTUP_HOME",
            "GOPATH", "GOMODCACHE", "GOCACHE", "SLOT_JOB",
        ], name) || startswith(name, "LC_") || startswith(name, "NIX_")
    }

    /// Folders that a check builds or fetches for itself and never copies.
    query checkSkipPath(relative: String) -> Bool {
        let parts = split(relative, "/");
        let name = if len(parts) == 0 { "" } else { parts[len(parts) - 1] };
        name == ".git" || name == "node_modules" || relative == "runtime/target"
            || relative == "target/debug" || relative == "target/release"
            || relative == "target/spec-tool" || relative == "target/catalog"
            || relative == "build/bin" || relative == "build/drive"
            || relative == "build/catalog" || relative == "build/catalog.tar"
            || relative == "build/website"
    }

    /// Folders of the person that a check never sees, also behind
    /// `--ro-bind / /`.
    query maskedHomeDirs() -> List<String> {
        [
            ".ssh", ".gnupg", ".aws", ".config/entaxis",
            ".local/share/entaxis/agents", ".config/gh", ".kube", ".docker",
        ]
    }

    /// Secret files of the person that a check sees as an empty device.
    query maskedHomeFiles() -> List<String> {
        [".netrc", ".git-credentials", ".cargo/credentials", ".cargo/credentials.toml"]
    }

    /// Whether a file or folder name holds credentials and stays hidden from
    /// the workspace tools. The name is already lowercase.
    query pathNameDenied(lower: String) -> Bool {
        contains([
            ".git", ".ssh", ".gnupg", ".netrc", ".npmrc", ".pypirc",
            "credentials", "secret", "secrets", "id_rsa", "id_ed25519",
            ".aws", ".kube", ".docker", ".git-credentials", ".htpasswd",
            "id_ecdsa", "id_dsa", "id_rsa.pub", "id_ed25519.pub",
            "kubeconfig", "terraform.tfvars",
        ], lower)
            || startswith(lower, ".env")
            || endswith(lower, ".pem")
            || endswith(lower, ".key")
            || endswith(lower, ".p12")
            || endswith(lower, ".pfx")
            || endswith(lower, ".jks")
            || endswith(lower, ".kdbx")
            || endswith(lower, ".keystore")
            || endswith(lower, ".tfstate")
            || endswith(lower, ".tfstate.backup")
            || endswith(lower, ".tfvars")
            || (startswith(lower, "service-account") && endswith(lower, ".json"))
    }

    /// Run a check inside `slot --here` unless we are already inside one.
    query checkArgv(words: List<String>, inSlot: Bool, slot: String?) -> List<String> {
        if !inSlot && slot != null && len(slot) > 0 {
            [slot, "--here", "--"] + words
        } else {
            words
        }
    }

    /// Whether a web link is safe to open: only http(s) with no credentials,
    /// and a domain that is not localhost or a public IP. The domain is
    /// already lowercase without trailing dots.
    query webUrlAllowed(scheme: String, hasUserinfo: Bool, domain: String?, ipPublic: Bool) -> Bool {
        (scheme == "https" || scheme == "http") && !hasUserinfo
            && (if domain != null {
                len(domain) > 0 && domain != "localhost" && !endswith(domain, ".localhost")
            } else {
                ipPublic
            })
    }

    /// Subpaths of a workspace that a check reads read-only: the spec tool
    /// and the catalog it uses.
    query checkRoBindSubpaths() -> List<String> {
        ["target/spec-tool", "target/catalog"]
    }

    /// The `spec check` argv of a workspace: the pinned spec tool with the
    /// pinned catalog when present, otherwise bare `spec check`.
    query checkValidateArgv(specBin: String, catalogDir: String) -> List<String> {
        let bin = if specBin == "" { "spec" } else { specBin };
        if catalogDir != "" {
            ["env", "XDG_DATA_HOME=" + catalogDir, bin, "check"]
        } else {
            [bin, "check"]
        }
    }

    /// The `bwrap` argv that confines a check: the host read-only, an empty
    /// `/tmp`, the person's secrets masked, the copy bound writable over the
    /// workspace, the tools bound read-only, then the inner command.
    query checkBwrapArgv(
        workspace: String,
        copy: String,
        maskedDirs: List<String>,
        maskedFiles: List<String>,
        roBinds: List<String>,
        inner: List<String>,
    ) -> List<String> {
        let base: List<String> = [
            "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
            "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
            "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
        ];
        let dirs: List<String> = fold(maskedDirs, base, |acc, dir|
            acc + ["--tmpfs", dir]);
        let files: List<String> = fold(maskedFiles, dirs, |acc, file|
            acc + ["--ro-bind", "/dev/null", file]);
        let bound: List<String> = files + ["--bind", copy, workspace];
        let tools: List<String> = fold(roBinds, bound, |acc, tool|
            acc + ["--ro-bind", tool, tool]);
        tools + ["--chdir", workspace, "--"] + inner
    }

    /// The `bwrap` argv that confines an opt-in shell command: the host
    /// read-only, an empty `/tmp`, the person's secrets masked, the workspace
    /// writable or read-only as asked, then the shell command.
    query shellBwrapArgv(
        workspace: String,
        writable: Bool,
        maskedDirs: List<String>,
        maskedFiles: List<String>,
        command: String,
    ) -> List<String> {
        let base: List<String> = [
            "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
            "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
            "--unshare-pid", "--unshare-net", "--cap-drop", "ALL",
        ];
        let dirs: List<String> = fold(maskedDirs, base, |acc, dir|
            acc + ["--tmpfs", dir]);
        let files: List<String> = fold(maskedFiles, dirs, |acc, file|
            acc + ["--ro-bind", "/dev/null", file]);
        let bound: List<String> = if writable {
            files + ["--bind", workspace, workspace]
        } else {
            files + ["--ro-bind", workspace, workspace]
        };
        bound + ["--chdir", workspace, "--", "/bin/bash", "-lc", command]
    }

    /// The task file names a project may use, in the order they are tried.
    query checkTaskfileNames() -> List<String> {
        ["Taskfile.yml", "Taskfile.yaml", "taskfile.yml", "taskfile.yaml"]
    }

    /// The command of a check by the name of its task: `spec check` for
    /// `validate`, `task <task>` otherwise.
    query checkDefaultCommand(task: String) -> List<String> {
        if task == "validate" { ["spec", "check"] } else { ["task", task] }
    }

    /// The `timeout` argv that bounds a check: the hard kill grace, the limit
    /// in seconds, then the inner command.
    query checkTimeoutArgv(timeoutSecs: Int, inner: List<String>) -> List<String> {
        ["--kill-after=5", str(timeoutSecs)] + inner
    }

    scenario only-named-environment-variables-reach-a-check {
        step checkEnvAllowed("PATH") expect { result; };
        step checkEnvAllowed("HOME") expect { result; };
        step checkEnvAllowed("SLOT_JOB") expect { result; };
        step checkEnvAllowed("LC_ALL") expect { result; };
        step checkEnvAllowed("NIX_PATH") expect { result; };
        step checkEnvAllowed("OPENROUTER_API_KEY") expect { !result; };
        step checkEnvAllowed("AWS_SECRET_ACCESS_KEY") expect { !result; };
        step checkEnvAllowed("GITHUB_TOKEN") expect { !result; };
        step checkEnvAllowed("DB_PASSWORD") expect { !result; };
        step checkEnvAllowed("PATH_EXTRA") expect { !result; };
    }

    scenario heavy-folders-and-targets-are-skipped {
        step checkSkipPath(".git") expect { result; };
        step checkSkipPath("node_modules") expect { result; };
        step checkSkipPath("runtime/target") expect { result; };
        step checkSkipPath("target/debug") expect { result; };
        step checkSkipPath("target/release") expect { result; };
        step checkSkipPath("target/spec-tool") expect { result; };
        step checkSkipPath("target/catalog") expect { result; };
        step checkSkipPath("src") expect { !result; };
        step checkSkipPath("target") expect { !result; };
        step checkSkipPath("src/a.txt") expect { !result; };
    }

    scenario home-secrets-are-masked {
        step maskedHomeDirs() expect {
            result == [
                ".ssh", ".gnupg", ".aws", ".config/entaxis",
                ".local/share/entaxis/agents", ".config/gh", ".kube", ".docker",
            ];
        };
        step maskedHomeFiles() expect {
            result == [".netrc", ".git-credentials", ".cargo/credentials", ".cargo/credentials.toml"];
        };
    }

    scenario credential-path-names-are-denied {
        step pathNameDenied(".git") expect { result; };
        step pathNameDenied(".env.local") expect { result; };
        step pathNameDenied("server.pem") expect { result; };
        step pathNameDenied("service-account-prod.json") expect { result; };
        step pathNameDenied("id_ed25519") expect { result; };
        step pathNameDenied("README.md") expect { !result; };
        step pathNameDenied("src") expect { !result; };
        step pathNameDenied("Cargo.toml") expect { !result; };
        step pathNameDenied("env.rs") expect { !result; };
    }

    scenario check-argv-wraps-with-slot-only-outside-a-slot-job {
        step checkArgv(["task", "build"], false, "/usr/local/bin/slot")
            expect { result == ["/usr/local/bin/slot", "--here", "--", "task", "build"]; };
        step checkArgv(["task", "build"], true, "/usr/local/bin/slot")
            expect { result == ["task", "build"]; };
        step checkArgv(["task", "build"], false, null)
            expect { result == ["task", "build"]; };
        step checkArgv(["task", "build"], false, "")
            expect { result == ["task", "build"]; };
    }

    scenario web-links-open-only-when-http-and-public {
        step webUrlAllowed("https", false, "example.com", false) expect { result; };
        step webUrlAllowed("http", false, "sub.example.com", false) expect { result; };
        step webUrlAllowed("file", false, "example.com", false) expect { !result; };
        step webUrlAllowed("https", true, "example.com", false) expect { !result; };
        step webUrlAllowed("http", false, "localhost", false) expect { !result; };
        step webUrlAllowed("http", false, "sub.localhost", false) expect { !result; };
        step webUrlAllowed("http", false, "", false) expect { !result; };
        step webUrlAllowed("https", false, null, true) expect { result; };
        step webUrlAllowed("https", false, null, false) expect { !result; };
        step webUrlAllowed("https", false, "example.com", true) expect { result; };
    }

    scenario check-bwrap-argv-builds-confined-command {
        step checkRoBindSubpaths() expect {
            result == ["target/spec-tool", "target/catalog"];
        };
        step checkBwrapArgv(
            "/w", "/tmp/copy", ["/home/a/.ssh"], ["/home/a/.netrc"],
            ["/w/target/spec-tool"], ["task", "check"],
        ) expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
                "--tmpfs", "/home/a/.ssh",
                "--ro-bind", "/dev/null", "/home/a/.netrc",
                "--bind", "/tmp/copy", "/w",
                "--ro-bind", "/w/target/spec-tool", "/w/target/spec-tool",
                "--chdir", "/w", "--", "task", "check",
            ];
        };
        step checkBwrapArgv("/w", "/c", [], [], [], ["true"]) expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-net", "--unshare-pid", "--cap-drop", "ALL",
                "--bind", "/c", "/w", "--chdir", "/w", "--", "true",
            ];
        };
    }

    scenario shell-bwrap-argv-confines-writable-and-readonly-shells {
        step shellBwrapArgv(
            "/w", true, ["/home/a/.ssh"], ["/home/a/.netrc"], "ls",
        ) expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-pid", "--unshare-net", "--cap-drop", "ALL",
                "--tmpfs", "/home/a/.ssh",
                "--ro-bind", "/dev/null", "/home/a/.netrc",
                "--bind", "/w", "/w",
                "--chdir", "/w", "--", "/bin/bash", "-lc", "ls",
            ];
        };
        step shellBwrapArgv("/w", false, [], [], "pwd") expect {
            result == [
                "/usr/bin/bwrap", "--ro-bind", "/", "/", "--dev", "/dev",
                "--proc", "/proc", "--tmpfs", "/tmp", "--die-with-parent",
                "--unshare-pid", "--unshare-net", "--cap-drop", "ALL",
                "--ro-bind", "/w", "/w",
                "--chdir", "/w", "--", "/bin/bash", "-lc", "pwd",
            ];
        };
    }

    scenario check-validate-argv-pins-spec-tool-and-catalog {
        step checkValidateArgv("target/spec-tool/v1/bin/spec", "target/catalog/v1")
            expect { result == ["env", "XDG_DATA_HOME=target/catalog/v1", "target/spec-tool/v1/bin/spec", "check"]; };
        step checkValidateArgv("", "") expect { result == ["spec", "check"]; };
        step checkValidateArgv("target/spec-tool/v1/bin/spec", "")
            expect { result == ["target/spec-tool/v1/bin/spec", "check"]; };
    }

    scenario check-timeout-argv-bounds-a-check {
        step checkTimeoutArgv(600, ["task", "check"]) expect {
            result == ["--kill-after=5", "600", "task", "check"];
        };
        step checkTimeoutArgv(5, []) expect {
            result == ["--kill-after=5", "5"];
        };
    }

    scenario check-taskfile-names-and-default-command {
        step checkTaskfileNames()
            expect { result == ["Taskfile.yml", "Taskfile.yaml", "taskfile.yml", "taskfile.yaml"]; };
        step checkDefaultCommand("validate") expect { result == ["spec", "check"]; };
        step checkDefaultCommand("check") expect { result == ["task", "check"]; };
        step checkDefaultCommand("test") expect { result == ["task", "test"]; };
    }
}
