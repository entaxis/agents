systems 2

package live;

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

    /// Fail closed: an empty allowlist refuses every tool, and so does an
    /// empty tool name.
    query mcpToolAllowed(allowed: List<String>, name: String) -> Bool {
        len(name) > 0 && contains(allowed, name)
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

    scenario mcp-tools-are-allowed-only-when-listed {
        step mcpToolAllowed([], "ping") expect { !result; };
        step mcpToolAllowed(["ping", "env"], "ping") expect { result; };
        step mcpToolAllowed(["ping", "env"], "env") expect { result; };
        step mcpToolAllowed(["ping", "env"], "hidden") expect { !result; };
        step mcpToolAllowed(["ping"], "") expect { !result; };
    }
}
