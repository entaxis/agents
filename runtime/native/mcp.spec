systems 2

package live;

/// MCP policy: tool allowlists, config path lookup and the status summary.
extend system ModelClient {
    /// Fail closed: an empty allowlist refuses every tool, and so does an
    /// empty tool name.
    query mcpToolAllowed(allowed: List<String>, name: String) -> Bool {
        len(name) > 0 && contains(allowed, name)
    }

    /// Where the client looks for the MCP config file, in order,
    /// matching `default_config_path()`.
    query mcpConfigPath(envPath: String?, xdgConfig: String?, home: String?) -> String? {
        if envPath != null && len(envPath) > 0 {
            envPath
        } else if xdgConfig != null && len(xdgConfig) > 0 {
            xdgConfig + "/entaxis/agents/mcp.json"
        } else if home != null && len(home) > 0 {
            home + "/.config/entaxis/agents/mcp.json"
        } else {
            null
        }
    }

    /// What a person reads when they list the MCP servers and their allowed
    /// tools.
    query mcpStatusSummary(names: List<String>, counts: List<Int>, path: String?) -> String {
        if len(names) == 0 {
            if path != null && len(path) > 0 {
                "No MCP servers configured (" + path + ")."
            } else {
                "No MCP servers configured."
            }
        } else {
            "MCP servers (" + str(len(names)) + "):\n"
                + join_with(map(range(len(names)), |i|
                    "  - " + names[i] + ": " + str(counts[i])
                        + (if counts[i] == 1 { " allowed tool" } else { " allowed tools" })
                ), "\n")
        }
    }

    scenario mcp-tools-are-allowed-only-when-listed {
        step mcpToolAllowed([], "ping") expect { !result; };
        step mcpToolAllowed(["ping", "env"], "ping") expect { result; };
        step mcpToolAllowed(["ping", "env"], "env") expect { result; };
        step mcpToolAllowed(["ping", "env"], "hidden") expect { !result; };
        step mcpToolAllowed(["ping"], "") expect { !result; };
    }

    scenario mcp-config-path-prefers-env-then-xdg-then-home {
        step mcpConfigPath("/custom.json", "/cfg", "/home/a") expect {
            result == "/custom.json";
        };
        step mcpConfigPath("", "/cfg", "/home/a") expect {
            result == "/cfg/entaxis/agents/mcp.json";
        };
        step mcpConfigPath(null, "", "/home/a") expect {
            result == "/home/a/.config/entaxis/agents/mcp.json";
        };
        step mcpConfigPath(null, null, null) expect { result == null; };
        step mcpConfigPath(null, null, "") expect { result == null; };
    }

    scenario mcp-status-summary-lists-servers-and-tool-counts {
        step mcpStatusSummary([], [], null) expect { result == "No MCP servers configured."; };
        step mcpStatusSummary([], [], "/tmp/mcp.json") expect {
            result == "No MCP servers configured (/tmp/mcp.json).";
        };
        step mcpStatusSummary([], [], "") expect { result == "No MCP servers configured."; };
        step mcpStatusSummary(["alpha", "beta"], [2, 1], "/tmp/mcp.json") expect {
            result == "MCP servers (2):\n  - alpha: 2 allowed tools\n  - beta: 1 allowed tool";
        };
        step mcpStatusSummary(["only"], [1], null) expect {
            result == "MCP servers (1):\n  - only: 1 allowed tool";
        };
        step mcpStatusSummary(["zero"], [0], null) expect {
            result == "MCP servers (1):\n  - zero: 0 allowed tools";
        };
    }
}
