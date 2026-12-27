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

    /// Fail closed: an empty allowlist refuses every tool, and so does an
    /// empty tool name.
    query mcpToolAllowed(allowed: List<String>, name: String) -> Bool {
        len(name) > 0 && contains(allowed, name)
    }

    /// The spending line of a chat: what it cost, its exchanges and its meter.
    query usageLine(spent: String, budget: String, exchanges: Int, meter: String) -> String {
        spent + " spent of " + budget + " · " + str(exchanges)
            + (if exchanges == 1 { " exchange · " } else { " exchanges · " })
            + meter
    }

    /// Run a check inside `slot --here` unless we are already inside one.
    query checkArgv(words: List<String>, inSlot: Bool, slot: String?) -> List<String> {
        if !inSlot && slot != null && len(slot) > 0 {
            [slot, "--here", "--"] + words
        } else {
            words
        }
    }

    /// What to tell the model when a reply was cut off at the output limit.
    query outputLimitGuidance(limit: Int, hasTools: Bool) -> String {
        "the reply was cut off at the output limit of " + str(limit) + " tokens. "
            + (if hasTools {
                "If a file write was too large, split it into smaller write_file or edit_file calls of under about 150 lines each and continue in later calls, or keep your answer brief"
            } else {
                "Keep your answer brief"
            })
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

    scenario mcp-tools-are-allowed-only-when-listed {
        step mcpToolAllowed([], "ping") expect { !result; };
        step mcpToolAllowed(["ping", "env"], "ping") expect { result; };
        step mcpToolAllowed(["ping", "env"], "env") expect { result; };
        step mcpToolAllowed(["ping", "env"], "hidden") expect { !result; };
        step mcpToolAllowed(["ping"], "") expect { !result; };
    }

    scenario usage-line-names-exchanges-and-meter {
        step usageLine("USD 0.01", "USD 0.25", 1, "~12 / 64k ctx")
            expect { result == "USD 0.01 spent of USD 0.25 · 1 exchange · ~12 / 64k ctx"; };
        step usageLine("USD 0.04", "USD 0.25", 3, "~2k ctx")
            expect { result == "USD 0.04 spent of USD 0.25 · 3 exchanges · ~2k ctx"; };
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

    scenario output-limit-guidance-asks-for-smaller-writes {
        step outputLimitGuidance(4096, true) expect {
            result == "the reply was cut off at the output limit of 4096 tokens. If a file write was too large, split it into smaller write_file or edit_file calls of under about 150 lines each and continue in later calls, or keep your answer brief";
        };
        step outputLimitGuidance(4096, false) expect {
            result == "the reply was cut off at the output limit of 4096 tokens. Keep your answer brief";
        };
    }
}
