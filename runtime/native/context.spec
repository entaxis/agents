systems 2

package live;

use agents;

/// What a request still carries when it has no room for the whole dialogue.
/// All sizes are bytes of the encoded request. The wire measures them.

/// One result of a call. `saves` is what a line in its place saves, and `age`
/// counts the results after it. `again`: the same call went well later.
/// `changed`: a later call changed the file, or created or deleted one below the
/// listed folder. The program finds the two in one pass, because the rule would
/// have to compare each result with every other.
struct Piece {
    tool: agents::Tool;
    ok: Bool;
    saves: Int;
    age: Int;
    again: Bool;
    changed: Bool;
}

/// One round: its size with every result whole, and each result.
struct Weight {
    size: Int;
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

/// What a result saves as a line, and the reason that the line gives.
struct Trace {
    age: Int;
    saves: Int;
    shown: Shown;
}

/// A round whose results are all lines, where a line is shorter.
struct Least {
    size: Int;
    results: List<Trace>;
}

/// The first `count` of a list are taken, and `size` is what they lead to.
struct Taken {
    count: Int;
    size: Int;
}

/// The results up to `age` stay whole, and `room` is left. No older one stays
/// when the room is below 0.
struct Kept {
    age: Int;
    room: Int;
}

/// The tools whose result a later change makes old. A search names no file.
fn getsOld() -> List<agents::Tool> {
    [agents::Tool.read_file, agents::Tool.outline, agents::Tool.list_files]
}

/// A change, a failure and a refusal keep their text, and so does a result
/// that is no longer than its line.
fn trace(entry: Piece) -> Trace {
    let saves = if entry.ok && contains(agents::readTools(), entry.tool) { max(0, entry.saves) } else { 0 };
    Trace {
        age: entry.age, saves: saves,
        shown: if saves == 0 { Shown.whole }
            else if entry.again { Shown.newer }
            else if entry.changed && contains(getsOld(), entry.tool) { Shown.changed }
            else { Shown.room },
    }
}

fn least(round: Weight) -> Least {
    let results: List<Trace> = map(round.results, |e| trace(e));
    Least {size: round.size - sum(map(results, |t| t.saves)), results: results}
}

/// The results of a round. `alone` is the room of a round without any other.
fn judged(round: Least, alone: Int) -> List<Trace> {
    map(round.results, |t| if (t.shown == Shown.room || t.shown == Shown.changed) && round.size + t.saves > alone {
        Trace {age: t.age, saves: t.saves, shown: Shown.large}
    } else { t })
}

/// Drop the oldest rounds until the others fit. The first one that goes adds
/// the note.
fn dropped(rounds: List<Int>, all: Int, note: Int, budget: Int) -> Taken {
    fold(rounds, Taken {count: 0, size: all}, |t, n| if t.size <= budget { t }
        else { Taken {count: t.count + 1, size: t.size - n + (if t.count == 0 { note } else { 0 })} })
}

/// Drop the oldest earlier exchanges until the others fit in the room.
fn priorStart(room: Int, pairs: List<Int>) -> Int { dropped(pairs, sum(pairs), 0, room).count }

/// Keep results whole, the newest first, until one has no room.
fn keepNewest(newest: List<Trace>, room: Int) -> Kept {
    fold(newest, Kept {age: -1, room: room}, |k, t| if t.saves <= k.room { Kept {age: t.age, room: k.room - t.saves} }
        else { Kept {age: k.age, room: -1} })
}

extend system ModelIngress {
    /// Keep the newest results whole. A result that a later call replaced
    /// goes first, then the reads of files that changed, then the oldest.
    /// The earlier exchanges keep half of the room when the results of this
    /// prompt could fill it, but never at the cost of the newest result.
    /// The oldest rounds go as a whole, so that a call keeps its result, and
    /// only when the lines or the newest result have no room beside them.
    ///
    /// A prompt can have 1,000 results, and a program keeps a list as text.
    /// Read each list once: never index or cut one for every result.
    query fit(budget: Int, base: Int, note: Int, earlier: List<Int>, rounds: List<Weight>) -> Fit {
        require budget >= 0, base >= 0, note >= 0, all(earlier, |n| n > 0) else invalid-size;
        require all(rounds, |r| r.size > 0 && len(r.results) > 0) else invalid-size;
        let bare: List<Least> = map(rounds, |r| least(r));
        let sizes: List<Int> = map(bare, |r| r.size);
        let newest: Int = if len(sizes) == 0 { 0 } else { last(last(bare).results).saves };
        let roomy = dropped(sizes, base + sum(sizes), note, budget - newest);
        let gone = if roomy.count < len(sizes) { roomy } else { dropped(sizes, base + sum(sizes), note, budget) };
        require gone.size <= budget else context-full;
        let free = budget - gone.size;

        let alone: Int = budget - base - (if len(sizes) > 1 { note } else { 0 });
        let traces: List<Trace> = flatten(map(slice(bare, gone.count, len(sizes)), |r| judged(r, alone)));
        let current: List<Trace> = reverse(filter(traces, |t| t.shown == Shown.room));
        let outdated: List<Trace> = reverse(filter(traces, |t| t.shown == Shown.changed));

        let wanted: Int = if len(current) == 0 { 0 }
            else { max(first(current).saves, min(sum(map(current, |t| t.saves)), floor(free / 2))) };
        let prior = priorStart(max(0, free - wanted), earlier);
        let recent = keepNewest(current, free - sum(slice(earlier, prior, len(earlier))));
        let recentAge: Int = recent.age;
        let outdatedAge: Int = keepNewest(outdated, recent.room).age;
        Fit {earlier: prior, rounds: gone.count, shown: map(traces, |t|
            if t.shown == Shown.room && t.age <= recentAge { Shown.whole }
            else if t.shown == Shown.changed && t.age <= outdatedAge { Shown.whole }
            else { t.shown })}
    }
}
