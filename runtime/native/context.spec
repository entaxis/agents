systems 2

package live;

use agents;

/// What a request still carries when it has no room for the whole dialogue.
/// All sizes are bytes of the encoded request. The wire measures them.

/// One result of a call: its size, and the size of the line that says it was
/// removed. The texts of a change are left out of its action.
struct Piece {
    action: agents::WorkspaceAction;
    ok: Bool;
    whole: Int;
    line: Int;
}

/// One round: the size of its calls without the results, and each result.
struct Weight {
    calls: Int;
    results: List<Piece>;
}

/// How a request shows a result: `whole`, or as a line that gives the reason.
/// `newer`: a later result of the same call replaces it. `changed`: a later
/// call changed the file, or what the folder holds. `room`: newer results took
/// the room. `large`: it has no room even alone.
enum Shown { whole, newer, changed, room, large }

/// The earlier exchanges from `earlier` on, the rounds of this prompt from
/// `rounds` on, and every result of those rounds in order.
struct Fit {
    earlier: Int;
    rounds: Int;
    shown: List<Shown>;
}

/// What a result saves as a line, and what a later call can replace: the same
/// call, the file that it read or the folder that it listed. `moved` is a file
/// that came or went.
struct Trace {
    saves: Int;
    large: Bool;
    asked: agents::WorkspaceAction?;
    read: String?;
    listed: String?;
    changed: String?;
    moved: String?;
}

/// A file that came or went with the result `at`.
struct Move {
    at: Int;
    path: String?;
}

/// The first `count` of a list are taken, and `size` is what they lead to.
struct Taken {
    count: Int;
    size: Int;
}

fn isRead(entry: Piece) -> Bool {
    entry.ok && contains(agents::readTools(), agents::workspaceTool(entry.action))
}

/// The bytes that a line saves. A change, a failure and a refusal keep their
/// text, and so does a result that is no longer than its line.
fn saving(entry: Piece) -> Int {
    if isRead(entry) { max(0, entry.whole - entry.line) } else { 0 }
}

fn trace(entry: Piece, large: Bool) -> Trace {
    Trace {
        saves: saving(entry), large: large,
        asked: if isRead(entry) { entry.action } else { null },
        read: match entry.action {
            agents::WorkspaceAction.read_file(details) => details.path,
            agents::WorkspaceAction.outline(details) => details.path,
            _ => null,
        },
        listed: match entry.action { agents::WorkspaceAction.list_files(details) => details.path, _ => null },
        changed: if !entry.ok { null } else {
            match entry.action {
                agents::WorkspaceAction.edit_file(details) => details.path,
                agents::WorkspaceAction.write_file(details) => details.path,
                agents::WorkspaceAction.delete_file(details) => details.path,
                _ => null,
            }
        },
        moved: if !entry.ok { null } else {
            match entry.action {
                agents::WorkspaceAction.write_file(details) => details.path,
                agents::WorkspaceAction.delete_file(details) => details.path,
                _ => null,
            }
        },
    }
}

/// Whether a file is in a folder or deeper below it. A path can start with `.`.
fn isBelow(path: String, folder: String) -> Bool {
    let file = filter(split(path, "/"), |s| s != ".");
    let place = filter(split(folder, "/"), |s| s != ".");
    len(file) > len(place) && slice(file, 0, len(place)) == place
}

/// A round whose results are all lines, where a line is shorter.
fn least(round: Weight) -> Int {
    round.calls + sum(map(round.results, |e| e.whole - saving(e)))
}

/// Drop the oldest rounds until the others fit. The first one that goes adds
/// the note.
fn dropped(rounds: List<Int>, all: Int, note: Int, budget: Int) -> Taken {
    fold(rounds, Taken {count: 0, size: all}, |t, n| if t.size <= budget { t }
        else { Taken {count: t.count + 1, size: t.size - n + (if t.count == 0 { note } else { 0 })} })
}

/// Drop the oldest earlier exchanges until the others fit in the room.
fn priorStart(room: Int, pairs: List<Int>) -> Int { dropped(pairs, sum(pairs), 0, room).count }

extend system ModelIngress {
    /// Keep the newest results whole. A result that a later call replaced
    /// goes first, then the reads of files that changed, then the oldest.
    /// The earlier exchanges keep half of the room when the results of this
    /// prompt could fill it, but never at the cost of the newest result.
    /// The oldest rounds go as a whole, so that a call keeps its result, and
    /// only when the lines or the newest result have no room beside them.
    query fit(budget: Int, base: Int, note: Int, earlier: List<Int>, rounds: List<Weight>) -> Fit {
        require budget >= 0, base >= 0, note >= 0, all(earlier, |n| n > 0) else invalid-size;
        require all(rounds, |r| r.calls > 0 && len(r.results) > 0 && all(r.results, |e| e.whole >= 0 && e.line >= 0)) else invalid-size;
        let bare: List<Int> = map(rounds, |r| least(r));
        let newest = if len(rounds) == 0 { 0 } else { saving(last(last(rounds).results)) };
        let roomy = dropped(bare, base + sum(bare), note, budget - newest);
        let gone = if roomy.count < len(rounds) { roomy } else { dropped(bare, base + sum(bare), note, budget) };
        require gone.size <= budget else context-full;
        let free = budget - gone.size;

        // A program keeps a list as text. Never index one inside a loop over
        // another: a prompt can have 1,000 results.
        let alone = budget - base - (if len(rounds) > 1 { note } else { 0 });
        let traces: List<Trace> = flatten(map(slice(rounds, gone.count, len(rounds)), |r| {
            let own = least(r);
            map(r.results, |e| trace(e, own + saving(e) > alone))
        }));
        let asked: List<agents::WorkspaceAction?> = map(traces, |t| t.asked);
        let changed: List<String?> = map(traces, |t| t.changed);
        let savings: List<Int> = map(traces, |t| t.saves);
        let count = len(traces);
        let moves: List<Move> = filter(map(range(count), |i| Move {at: i, path: traces[i].moved}), |m| m.path != null);
        let lines: List<Shown> = map(range(count), |i| {
            let own = traces[i];
            if own.saves == 0 { Shown.whole }
            else if contains(slice(asked, i + 1, count), own.asked) { Shown.newer }
            else if own.large { Shown.large }
            else if own.read != null && contains(slice(changed, i + 1, count), own.read) { Shown.changed }
            else if own.listed != null && any(moves, |m| m.at > i && m.path != null && isBelow(m.path, own.listed)) { Shown.changed }
            else { Shown.room }
        });

        // The results that can stay whole, the most useful one first.
        let current = reverse(filter(range(count), |i| lines[i] == Shown.room));
        let order: List<Int> = flatten([current, reverse(filter(range(count), |i| lines[i] == Shown.changed))]);
        let first: Int = if len(current) > 0 { savings[current[0]] } else { 0 };
        let share: Int = max(first, min(sum(map(current, |i| savings[i])), floor(free / 2)));
        let prior = priorStart(max(0, free - share), earlier);
        let room: Int = free - sum(slice(earlier, prior, len(earlier)));
        let fits: Taken = fold(map(order, |i| savings[i]), Taken {count: 0, size: 0}, |t, n|
            Taken {count: if t.size + n <= room { t.count + 1 } else { t.count }, size: t.size + n});
        let whole: List<Int> = slice(order, 0, fits.count);
        Fit {earlier: prior, rounds: gone.count, shown: map(range(count), |i| if contains(whole, i) { Shown.whole } else { lines[i] })}
    }
}
