systems 2

package live;

fn counted(count: Int, name: String) -> String {
    str(count) + " " + name + if count == 1 { "" } else { "s" }
}

/// What an outline says about itself, in the first line of its result. Its rows
/// name lines in the words of a read, from 1 on. The offset and the limit beside
/// them are the ones that read these lines.
extend system ModelClient {
    /// `items` is null for a type of file that has no outline. `hidden` counts
    /// the items of the deepest levels that did not fit.
    query outlined(lines: Int, size: String, items: Int?, hidden: Int) -> String {
        require lines >= 0, hidden >= 0, items == null || items >= 0 else invalid-count;
        let found = if items == null { "" } else { ", " + counted(items, "item") };
        let next = if items == null { "There is no outline for this type of file. Read it with read_file" }
            else if items == 0 { "Read the file with read_file" }
            else { "Each row: lines, offset, limit, item. Give offset and limit to read_file as they are" };
        let less = if hidden > 0 { ". Left out: " + counted(hidden, "deeper item") } else { "" };
        "[" + counted(lines, "line") + ", " + size + found + less + ". " + next + "]"
    }

    scenario an-outline-says-how-to-read-an-item {
        step outlined(512, "28.1 KiB", 61, 0) expect {
            result == "[512 lines, 28.1 KiB, 61 items. Each row: lines, offset, limit, item. Give offset and limit to read_file as they are]";
        };
        step outlined(9000, "600.0 KiB", 200, 1) expect { contains(result, ", 200 items. Left out: 1 deeper item. Each row: lines, offset, limit, item."); };
        step outlined(1, "7 B", 0, 0) expect { result == "[1 line, 7 B, 0 items. Read the file with read_file]"; };
        step outlined(40, "1.2 KiB", null, 0) expect {
            result == "[40 lines, 1.2 KiB. There is no outline for this type of file. Read it with read_file]";
        };
        step outlined(-1, "0 B", null, 0) refused(invalid-count);
    }
}
