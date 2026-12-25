systems 2

package workforce;

/// An example for `runtime/workforce/program.spec`: one worker at a time, 20 cents for a run of `agent`, 10 cents for one of `reviewer`, which has no tools, and 300 cents for all runs together.
instance installed {
    system: Service;
    params: {
        total: 3000000,
        places: 1,
        limits: [
            {role: "agent", tools: ["list_files", "read_file", "search", "edit_file", "write_file"], ceiling: 200000, duration: 3000, writes: true},
            {role: "reviewer", tools: [], ceiling: 100000, duration: 1800, writes: false},
        ],
        mode: "supervised",
        hazards: ["write-outside-root", "read-hidden", "read-unbound", "environment-leak", "outlives-parent", "terminal-injection"],
        stops: ["write-outside-root", "read-hidden", "read-unbound", "environment-leak", "outlives-parent", "terminal-injection"],
        bounds: ["memory", "processes", "running-time"],
        sets: ["memory", "processes", "running-time"],
    };
}
