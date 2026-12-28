systems 2

package live;

use agentic-sdk;

/// What a request still carries when it has no room for the whole dialogue.
/// All sizes are bytes of the encoded request. The wire measures them.

/// One result of a call. `saves` is what a line in its place saves, and `age`
/// counts the results after it. `again`: the same call went well later.
/// `changed`: a later call changed the file, or created or deleted one below the
/// listed folder. The program finds the two in one pass, because the rule would
/// have to compare each result with every other.
struct Piece {
    tool: agentic-sdk::Tool;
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
fn getsOld() -> List<agentic-sdk::Tool> {
    [agentic-sdk::Tool.read_file, agentic-sdk::Tool.outline, agentic-sdk::Tool.list_files]
}

/// A change, a failure and a refusal keep their text, and so does a result
/// that is no longer than its line.
fn trace(entry: Piece) -> Trace {
    let saves = if entry.ok && contains(agentic-sdk::read_tools(), entry.tool) { max(0, entry.saves) } else { 0 };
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

/// The results that are whole when they have room.
fn open(rounds: List<Least>, alone: Int) -> List<Trace> {
    filter(flatten(map(rounds, |r| judged(r, alone))), |t| t.shown == Shown.room)
}

fn saved(results: List<Trace>) -> Int { sum(map(results, |t| t.saves)) }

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

extend system ModelClient {
    /// The room that a chat fills on its route. The client applies `fit` with
    /// it before each call, so that a gateway without that rule has nothing to
    /// cut. One message to the gateway holds 2 MiB. Only the gateway knows the
    /// definitions of the tools. They take less than what is left for them.
    query room(quote: Quote, tools: Int) -> Int {
        max(0, min(2 * 1024 * 1024, quote.context - quote.output - 1024) - 1024 - 512 * tools)
    }

    /// The room that `room` gives, narrowed to `maxBytes` when the route sets a
    /// cap above 0. A null or 0 cap leaves the room of `room`.
    query roomCapped(quote: Quote, tools: Int, maxBytes: Int?) -> Int {
        let base: Int = max(0, min(2 * 1024 * 1024, quote.context - quote.output - 1024) - 1024 - 512 * tools);
        if maxBytes != null && maxBytes > 0 { min(base, maxBytes) } else { base }
    }

    scenario a-context-cap-narrows-the-room-without-exceeding-the-route {
        step roomCapped(Quote {alias: "code", context: 262144, output: 8192, ceiling: 50, revision: 1}, 7, null) expect { result == 248320; };
        step roomCapped(Quote {alias: "code", context: 262144, output: 8192, ceiling: 50, revision: 1}, 7, 49152) expect { result == 49152; };
        step roomCapped(Quote {alias: "code", context: 262144, output: 8192, ceiling: 50, revision: 1}, 7, 500000) expect { result == 248320; };
        step roomCapped(Quote {alias: "code", context: 262144, output: 8192, ceiling: 50, revision: 1}, 7, 0) expect { result == 248320; };
    }

    scenario a-chat-stays-below-the-bound-of-its-route {
        step room(Quote {alias: "code", context: 262144, output: 8192, ceiling: 50, revision: 1}, 7) expect { result == 248320; };
        step room(Quote {alias: "code", context: 4000000, output: 8192, ceiling: 50, revision: 1}, 7) expect { result == 2092544; };
        step room(Quote {alias: "code", context: 4096, output: 1024, ceiling: 50, revision: 1}, 7) expect { result == 0; };
    }
}

extend system ModelIngress {
    /// The line for the oldest rounds when they are gone. The client and the
    /// gateway both use it.
    query removed(rounds: Int) -> String {
        require rounds > 0 else invalid-size;
        "[Removed to save room: the oldest rounds of tool calls for this prompt. Rounds removed: " + str(rounds) + ".]"
    }

    scenario the-model-reads-how-many-rounds-went {
        step removed(3) expect { result == "[Removed to save room: the oldest rounds of tool calls for this prompt. Rounds removed: 3.]"; };
        step removed(0) refused(invalid-size);
    }

    /// The line for the oldest prompts and answers when they are gone. A chat
    /// keeps only its newest ones, so nobody knows how many there were.
    query forgotten() -> String { "[Removed to save room: the oldest prompts and answers of this chat.]" }

    scenario the-model-reads-that-the-chat-began-earlier {
        step forgotten() expect { result == "[Removed to save room: the oldest prompts and answers of this chat.]"; };
    }

    /// Keep the newest results whole. A result that a later call replaced
    /// goes first, then the reads of files that changed, then the oldest.
    /// The earlier exchanges keep half of the room when the results of this
    /// prompt could fill it, but never at the cost of the newest result.
    /// The oldest rounds go as a whole, so that a call keeps its result, and
    /// only when the lines or the newest round have no room beside them. No
    /// earlier exchange goes for that round. When it has no room beside them,
    /// its newest result counts for it.
    ///
    /// A prompt can have 1,000 results, and a program keeps a list as text.
    /// Read each list once: never index or cut one for every result.
    query fit(budget: Int, base: Int, note: Int, earlier: List<Int>, rounds: List<Weight>) -> Fit {
        require budget >= 0, base >= 0, note >= 0, all(earlier, |n| n > 0) else invalid-size;
        require all(rounds, |r| r.size > 0 && len(r.results) > 0) else invalid-size;
        let bare: List<Least> = map(rounds, |r| least(r));
        let sizes: List<Int> = map(bare, |r| r.size);
        let count = len(sizes);
        let all: Int = base + sum(sizes);
        let alone: Int = budget - base - (if count > 1 { note } else { 0 });
        let newest = open(slice(bare, max(0, count - 1), count), alone);
        let result: Int = if len(newest) == 0 { 0 } else { last(newest).saves };

        // The earlier exchanges are settled first, beside the newest result.
        let one = dropped(sizes, all, note, budget - result);
        let few = if one.count < count { one } else { dropped(sizes, all, note, budget) };
        require few.size <= budget else context-full;
        let free = budget - few.size;
        let wanted: Int = max(result, min(saved(open(slice(bare, few.count, count), alone)), floor(free / 2)));
        let prior = priorStart(max(0, free - wanted), earlier);
        let words: Int = sum(slice(earlier, prior, len(earlier)));

        // More rounds go when that is enough for the whole newest round.
        let more = dropped(sizes, all, note, budget - words - saved(newest));
        let gone = if more.count < count { more } else { few };
        let traces: List<Trace> = flatten(map(slice(bare, gone.count, count), |r| judged(r, alone)));
        let current: List<Trace> = reverse(filter(traces, |t| t.shown == Shown.room));
        let outdated: List<Trace> = reverse(filter(traces, |t| t.shown == Shown.changed));
        let recent = keepNewest(current, budget - gone.size - words);
        let recentAge: Int = recent.age;
        let outdatedAge: Int = keepNewest(outdated, recent.room).age;
        Fit {earlier: prior, rounds: gone.count, shown: map(traces, |t|
            if t.shown == Shown.room && t.age <= recentAge { Shown.whole }
            else if t.shown == Shown.changed && t.age <= outdatedAge { Shown.whole }
            else { t.shown })}
    }
}
