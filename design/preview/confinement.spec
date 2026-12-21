systems 2

package preview;

/// A view inside one run. The host must give each run a distinct backing workspace.
system Workspace {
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
        reads: Int = 0;
        staged: String? = null;
    }

    operation inspect(file: String) answers { ok: Bool }
        via boundary::fs_read { path: file }
    {
        require answer.ok else unavailable;
        update { reads: state.reads + 1 };
    }

    operation stage(file: String, patch: String) answers { ok: Bool }
        via boundary::fs_write { path: file, content: patch }
    {
        require answer.ok else not-saved;
        update { staged: file };
    }
}

/// A patch producer inherits the read-only source tree and can write only to its output tree.
#[extends(Workspace)]
system PatchWorkspace {
    confine { roots: ["work/source", "work/out"]; }

    #[host({inspect: [{ok: true}], stage: [{ok: true}, {ok: false}]})]
    scenario isolated {
        step inspect(file: "work/private/key") refused(outside);
        step inspect(file: "work/source/retry.go");
        step stage(file: "work/source/retry.go", patch: "p7") refused(read-only);
        step stage(file: "work/other/p7", patch: "p7") refused(outside);
        step stage(file: "work/outside/p7", patch: "p7") refused(outside);
        step stage(file: "work/out/../source/retry.go", patch: "p7") refused(outside);
        step expect { state.staged == null; state.reads == 1; };
        step stage(file: "work/out/p7", patch: "p7");
        step stage(file: "work/out/p8", patch: "p8") refused(not-saved);
        expect { state.staged == "work/out/p7"; }
    }
}
