systems 2

package limits;

/// What every worker of a run may touch at most. A worker can only narrow it.
/// The file calls are simulated. Nothing here confines a real process.
system Ceiling {
    confine {
        roots: ["work"];
        read_only: ["work/source"];
        homes: [];
        secrets: [];
        programs: [];
        env: [];
        listen: [];
        connect: [];
        redirects: 0;
    }

    state {
        read: List<String> = [];
        written: List<String> = [];
    }

    operation inspect(file: String) answers { ok: Bool }
        via boundary::fs_read { path: file }
    {
        require answer.ok else unavailable;
        update { read: if contains(state.read, file) { state.read } else { append(state.read, file) } };
    }

    operation store(file: String) answers { ok: Bool }
        via boundary::fs_write { path: file, content: "p7" }
    {
        require answer.ok else not-saved;
        update { written: if contains(state.written, file) { state.written } else { append(state.written, file) } };
    }
}

/// Reads the sources and writes only its own output.
#[extends(Ceiling)]
system Coder {
    confine { roots: ["work/source", "work/coder"]; }

    explore {
        actions: ["inspect", "store"];
        inputs: {
            inspect: {file: ["work/source/a", "work/coder/a", "work/reviewer/a", "work/coder/../reviewer/a", "home/key"]},
            store: {file: ["work/source/a", "work/coder/a", "work/reviewer/a", "work/coder/../reviewer/a", "home/key"]},
        };
    }

    property writes-only-its-own-output {
        formula: "AG {all(state.written, |f| f == \"work/coder/a\")}";
    }

    property reads-only-what-it-was-given {
        formula: "AG {all(state.read, |f| f == \"work/source/a\" || f == \"work/coder/a\")}";
    }

    property can-do-its-work {
        formula: "EF {contains(state.read, \"work/source/a\") && contains(state.written, \"work/coder/a\")}";
    }
}

/// Reads the sources and the coder's output. It writes nothing outside its own notes.
#[extends(Ceiling)]
system Reviewer {
    confine { roots: ["work/source", "work/coder", "work/reviewer"]; read_only: ["work/source", "work/coder"]; }

    explore {
        actions: ["inspect", "store"];
        inputs: {
            inspect: {file: ["work/source/a", "work/coder/a", "work/reviewer/a", "home/key"]},
            store: {file: ["work/source/a", "work/coder/a", "work/reviewer/a", "home/key"]},
        };
    }

    property writes-only-its-own-notes {
        formula: "AG {all(state.written, |f| f == \"work/reviewer/a\")}";
    }

    property reads-nothing-outside-the-run {
        formula: "AG {!contains(state.read, \"home/key\")}";
    }

    property can-do-its-work {
        formula: "EF {contains(state.read, \"work/coder/a\") && contains(state.written, \"work/reviewer/a\")}";
    }
}
