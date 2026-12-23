systems 2

package live;

/// What a read says about itself, in the first line of its result. The tool
/// writes that line before the text of the file, so no file can imitate it.
/// Lines count from 1, as in a search. An offset skips lines: the last line
/// that a result holds is also the offset of the rest.
extend system ModelClient {
    /// `split` says that the last line itself did not fit whole.
    query extent(offset: Int, shown: Int, total: Int, split: Bool) -> String {
        require offset >= 0, shown >= 0, total >= 0 else invalid-range;
        require shown == 0 || offset + shown <= total, shown > 0 || !split else invalid-range;
        let end = offset + shown;
        let held = if total == 0 { "the file is empty" }
            else if shown == 0 { "no line after offset " + str(offset) + ". Lines in the file: " + str(total) }
            else { "lines " + str(offset + 1) + " to " + str(end) + " of " + str(total) };
        let cut = if split { ". Line " + str(end) + " is cut" } else { "" };
        let rest = if shown > 0 && end < total { ". The rest starts at offset " + str(end) } else { "" };
        "[" + held + cut + rest + "]"
    }

    scenario a-read-says-what-it-holds {
        step extent(0, 126, 126, false) expect { result == "[lines 1 to 126 of 126]"; };
        step extent(0, 400, 900, false) expect { result == "[lines 1 to 400 of 900. The rest starts at offset 400]"; };
        step extent(400, 500, 900, false) expect { result == "[lines 401 to 900 of 900]"; };
        step extent(4, 1, 9, true) expect { result == "[lines 5 to 5 of 9. Line 5 is cut. The rest starts at offset 5]"; };
        step extent(0, 1, 1, true) expect { result == "[lines 1 to 1 of 1. Line 1 is cut]"; };
    }

    scenario a-read-past-the-end-gives-the-length {
        step extent(500, 0, 126, false) expect { result == "[no line after offset 500. Lines in the file: 126]"; };
        step extent(126, 0, 126, false) expect { result == "[no line after offset 126. Lines in the file: 126]"; };
        step extent(0, 0, 0, false) expect { result == "[the file is empty]"; };
        step extent(100, 30, 126, false) refused(invalid-range);
        step extent(-1, 0, 1, false) refused(invalid-range);
        step extent(0, 0, 1, true) refused(invalid-range);
    }
}
