systems 2

package live;

/// A terminal chat is a read-only, one-turn process. The host replays only the
/// completed rounds of this conversation. The gateway owns model selection.
enum Vendor { codex, claude }

struct VendorPlan {
    vendor: Vendor;
    path: String;
    arguments: List<String>;
}

fn codexArguments(base: String, workspace: Bool) -> List<String> {
    [
        "app-server", "--stdio", "-c", "model_provider=\"gateway\"",
        "-c", "model_providers.gateway={name=\"gateway\", base_url=\"" + base
            + "/v1\", wire_api=\"responses\", request_max_retries=0, stream_max_retries=0}",
        "-c", "web_search=\"disabled\"", "-c", "features.shell_tool=" + str(workspace),
        "-c", "analytics.enabled=false",
    ]
}

fn claudeArguments(alias: String, turns: Int, workspace: Bool) -> List<String> {
    [
        "-p", "--bare", "--model", alias, "--max-turns", str(turns),
        "--no-session-persistence", "--verbose", "--output-format", "stream-json",
        "--include-partial-messages", "--disable-slash-commands", "--strict-mcp-config",
        "--permission-mode", "dontAsk", "--setting-sources", "",
        "--tools", if workspace { "Read,Glob,Grep" } else { "" },
        "--allowedTools", if workspace { "Read,Glob,Grep" } else { "" },
    ]
}

extend system ModelClient {
    query vendorPlan(agent: String, alias: String, turns: Int, workspace: Bool, writable: Bool, restricted: Bool, port: Int) -> VendorPlan {
        require agent == "codex" || agent == "claude" else unknown-agent;
        require matches_regex(alias, "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$") else invalid-model;
        require turns >= 1 && turns <= 128 && port > 0 && port <= 65535 else invalid-limits;
        require !writable && !restricted else unsupported-grants;
        if agent == "codex" {
            VendorPlan {
                vendor: Vendor.codex, path: "/v1/responses",
                arguments: codexArguments("http://127.0.0.1:" + str(port), workspace),
            }
        } else {
            VendorPlan {
                vendor: Vendor.claude, path: "/v1/messages",
                arguments: claudeArguments(alias, turns, workspace),
            }
        }
    }

    /// The caller reserves the remaining allowance before each outbound request.
    /// No second attempt is allowed after a missing charge.
    query vendorReserve(path: String, attempted: String, budget: Int, used: Int, turns: Int, maximum: Int) -> Int {
        require attempted == path else wrong-endpoint;
        require turns >= 0 && turns < maximum else turn-limit;
        require used >= 0 && used <= budget else over-budget;
        budget - used
    }

    scenario vendor-admission {
        step vendorPlan("codex", "review", 2, true, false, false, 4100)
            expect { result.path == "/v1/responses"; contains(result.arguments, "app-server"); };
        step vendorPlan("claude", "reader", 1, false, false, false, 4100)
            expect { result.path == "/v1/messages"; !contains(result.arguments, "Read,Glob,Grep"); };
        step vendorPlan("other", "read", 1, false, false, false, 4100) refused(unknown-agent);
        step vendorPlan("claude", "read", 1, true, true, false, 4100) refused(unsupported-grants);
        step vendorPlan("codex", "read", 1, true, false, true, 4100) refused(unsupported-grants);
        step vendorPlan("codex", "--model", 1, true, false, false, 4100) refused(invalid-model);
        step vendorReserve("/v1/responses", "/v1/messages", 6, 3, 0, 1) refused(wrong-endpoint);
        step vendorReserve("/v1/messages", "/v1/messages", 6, 3, 0, 1) expect { result == 3; };
        step vendorReserve("/v1/messages", "/v1/messages", 6, 3, 1, 1) refused(turn-limit);
        step vendorReserve("/v1/messages", "/v1/messages", 6, 7, 0, 1) refused(over-budget);
    }
}
