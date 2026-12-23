systems 2

package live;

fn counted(count: Int, name: String) -> String {
    str(count) + " " + name + if count == 1 { "" } else { "s" }
}

/// What an outline says about itself, in the first line of its result. Its rows
/// count lines like the offset of a read, so the first line of an item is the
/// offset that reads it.
extend system ModelClient {
    /// `items` is null for a type of file that has no outline. `hidden` counts
    /// the items of the deepest levels that did not fit.
    query outlined(lines: Int, size: String, items: Int?, hidden: Int) -> String {
        require lines >= 0, hidden >= 0, items == null || items >= 0 else invalid-count;
        let found = if items == null { "" } else { ", " + counted(items, "item") };
        let next = if items == null { "There is no outline for this type of file. Read it with read_file" }
            else if items == 0 { "Read the file with read_file" }
            else { "A row starts with its first and last line. To read it, call read_file with offset = first and limit = last - first + 1" };
        let less = if hidden > 0 { ". Left out: " + counted(hidden, "deeper item") } else { "" };
        "[" + counted(lines, "line") + ", " + size + found + less + ". " + next + "]"
    }

    scenario an-outline-says-how-to-read-an-item {
        step outlined(512, "28.1 KiB", 61, 0) expect {
            result == "[512 lines, 28.1 KiB, 61 items. A row starts with its first and last line. To read it, call read_file with offset = first and limit = last - first + 1]";
        };
        step outlined(9000, "600.0 KiB", 200, 1) expect { contains(result, ", 200 items. Left out: 1 deeper item. A row starts"); };
        step outlined(1, "7 B", 0, 0) expect { result == "[1 line, 7 B, 0 items. Read the file with read_file]"; };
        step outlined(40, "1.2 KiB", null, 0) expect {
            result == "[40 lines, 1.2 KiB. There is no outline for this type of file. Read it with read_file]";
        };
        step outlined(-1, "0 B", null, 0) refused(invalid-count);
    }
}
