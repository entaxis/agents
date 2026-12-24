systems 2

package live;

/// What goes with a delete, as the tool saw it. The program quotes the names,
/// the first ones of all files and the first ones that Git does not hold.
struct Going {
    folder: Bool;
    files: Int;
    size: String;
    names: List<String>;
    lost: Int;
    lostNames: List<String>;
}

/// The first names of `count` things, and how many more there are.
fn namesOf(names: List<String>, count: Int) -> String {
    fold(names, "", |all, n| if all == "" { n } else { all + ", " + n })
        + if count > len(names) { " and " + str(count - len(names)) + " more" } else { "" }
}

/// What a person reads before a delete. A line that starts with `!` is a
/// warning, and it comes first.
extend system ModelClient {
    /// `lines` is null for a folder and for a file that is no text.
    query going(what: Going, lines: Int?) -> List<String> {
        require what.files >= 0, what.folder || what.files == 1 else invalid-count;
        require what.lost >= 0, what.lost <= what.files, len(what.names) <= what.files, len(what.lostNames) <= what.lost else invalid-count;
        let files = counted(what.files, "file");
        let warning = if what.lost == 0 { "" }
            else if what.lost == what.files { "! Git does not hold this content. Nobody can restore it" }
            else { "! Git does not hold " + str(what.lost) + " of " + files + " as they are now. Nobody can restore " + namesOf(what.lostNames, what.lost) };
        let facts = if what.folder && what.files == 0 { "  0 files. The folder is empty" }
            else if what.folder { "  " + files + ", " + what.size + ": " + namesOf(what.names, what.files) }
            else if lines == null { "  " + what.size }
            else { "  " + counted(lines, "line") + ", " + what.size };
        let back = if what.files == 0 || what.lost > 0 { "" }
            else { "  Git holds this content. `git restore` brings it back" };
        filter([warning, facts, back], |line| line != "")
    }

    scenario a-delete-says-what-goes {
        step going(Going {folder: false, files: 1, size: "14 B", names: ["\"a\""], lost: 0, lostNames: []}, 3) expect {
            result == ["  3 lines, 14 B", "  Git holds this content. `git restore` brings it back"];
        };
        step going(Going {folder: true, files: 7, size: "2.0 KiB", names: ["\"d/a\"", "\"d/b\""], lost: 0, lostNames: []}, null) expect {
            result == ["  7 files, 2.0 KiB: \"d/a\", \"d/b\" and 5 more", "  Git holds this content. `git restore` brings it back"];
        };
        step going(Going {folder: true, files: 0, size: "0 B", names: [], lost: 0, lostNames: []}, null) expect {
            result == ["  0 files. The folder is empty"];
        };
    }

    /// The first line says it when nobody can bring the content back.
    scenario a-loss-comes-first {
        step going(Going {folder: false, files: 1, size: "14 B", names: ["\"a\""], lost: 1, lostNames: ["\"a\""]}, null) expect {
            result == ["! Git does not hold this content. Nobody can restore it", "  14 B"];
        };
        step going(Going {folder: true, files: 3, size: "9 B", names: ["\"d/a\"", "\"d/b\"", "\"d/c\""], lost: 2, lostNames: ["\"d/b\""]}, null) expect {
            result == [
                "! Git does not hold 2 of 3 files as they are now. Nobody can restore \"d/b\" and 1 more",
                "  3 files, 9 B: \"d/a\", \"d/b\", \"d/c\"",
            ];
        };
        step going(Going {folder: false, files: 2, size: "9 B", names: [], lost: 0, lostNames: []}, null) refused(invalid-count);
        step going(Going {folder: true, files: 2, size: "9 B", names: [], lost: 3, lostNames: []}, null) refused(invalid-count);
    }
}
