//! The served program orders the worker in one place. While the model is asked for a run, one part
//! after the other ends. Each request that reaches the model is counted.
use super::{
    installed::{Caller, Work},
    *,
};

const WORKER: &str = "agents-place@1.service";
/// `ceiling` of the role `agent` and `total` in `cases/workforceInstall.spec`.
const CEILING: i64 = 200_000;
const TOTAL: i64 = 3_000_000;

/// How a run ended, with its cost. The place is free for the next one.
fn closed(caller: &mut Caller, key: &str) -> Value {
    let end = caller.end(key);
    caller.release(key);
    end
}

/// Each path in a folder with the time of its last change and, of a file, what it holds.
fn state(dir: &Path) -> Vec<(PathBuf, std::time::SystemTime, Vec<u8>)> {
    let changed = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
    let mut found = vec![(dir.to_owned(), changed(dir), Vec::new())];
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(state(&path));
        } else {
            found.push((path.clone(), changed(&path), fs::read(&path).unwrap()));
        }
    }
    found.sort();
    found
}

pub fn run(site: &Site, program: [&Path; 3], gateway: Ends, asked: &AtomicUsize) {
    let count = || asked.load(Ordering::SeqCst);
    // Starts a run and waits until the model is asked for it.
    let begin = |caller: &mut Caller, key: &str, duration: i64| {
        let before = count();
        assert_eq!(caller.order(key, CEILING, duration), "done", "{key}");
        until(&format!("the request of {key}"), 30, || {
            (count() == before + 1).then_some(())
        });
    };
    let kill_worker = || site.systemctl(&["kill", "--signal=KILL", WORKER]);
    let memory = |limit: &str| {
        let limit = format!("MemoryMax={limit}");
        site.systemctl(&["set-property", "--runtime", WORKER, &limit])
    };
    // Each run that comes to its end makes this file anew.
    let made = site.trees().join("copy-1/created.txt");
    let summary = json!([{"name":"summary","value":{"text":"done"}}]);
    let completed = json!([22, true, {"completed":{"fields":summary,"change":null}}]);

    let manager = site.manager();
    let work = Work::new(site, program);
    let (host, mut caller) = work.begin();
    assert_eq!(caller.start("paid", CEILING), "done");
    assert_eq!(closed(&mut caller, "paid"), completed);
    fs::remove_file(&made).unwrap();

    // The second role of the example, with its highest values and without a tool.
    let tree = site.trees().join("copy-1");
    let untouched = state(&tree);
    let review = json!({"start":{"key":"review","task":{"role":"reviewer","goal":"Is the change right?",
        "workspace":"copy-1","tools":[],"ceiling":100_000,"duration":1_800,
        "fields":[{"name":"passed","kind":"flag","required":true},{"name":"note","kind":"text","required":true}]}}});
    assert_eq!(caller.ask(&review), "done");
    let fields = json!([{"name":"note","value":{"text":"Nothing to change."}},{"name":"passed","value":{"flag":true}}]);
    let end = closed(&mut caller, "review");
    assert_eq!(
        end,
        json!([11, true, {"completed":{"fields":fields,"change":null}}])
    );
    assert_eq!(state(&tree), untouched);
    println!("reviewer: answered without a tool, and the workspace is as before");

    begin(&mut caller, "wait-worker", 60);
    kill_worker();
    let end = closed(&mut caller, "wait-worker");
    assert_eq!(end, json!([0, false, "stopped"]));
    println!("worker: killed, and nobody knows its cost");

    begin(&mut caller, "program-killed", 60);
    drop((host, caller));
    let (host, mut caller) = work.begin();
    assert_eq!(closed(&mut caller, "program-killed"), completed);
    fs::remove_file(&made).unwrap();
    println!("program: killed, and the run went on and came to its end");

    begin(&mut caller, "wait-time", 3);
    let end = closed(&mut caller, "wait-time");
    assert_eq!(end, json!([0, false, {"failed":"timeout"}]));
    assert_eq!(caller.start("used-up", 5_000), "done");
    let end = closed(&mut caller, "used-up");
    assert_eq!(end, json!([2_004, true, {"failed":"overBudget"}]));
    begin(&mut caller, "wait-memory", 60);
    memory("1M");
    let end = closed(&mut caller, "wait-memory");
    assert_eq!(end, json!([0, false, {"limited":"memory"}]));
    memory("8G");
    println!("limits: the time, the ceiling and the memory each ended a run");

    // This is what a restart of the machine leaves: no process, and all files.
    begin(&mut caller, "wait-manager", 60);
    drop((host, caller, manager));
    gone(&site.base);
    let _manager = site.manager();
    let (host, mut caller) = work.begin();
    let end = closed(&mut caller, "wait-manager");
    assert_eq!(end, json!([0, false, "lost"]));
    let before = count();
    for (key, ceiling, duration) in [
        ("paid", CEILING, 60),
        ("wait-worker", CEILING, 60),
        ("program-killed", CEILING, 60),
        ("wait-time", CEILING, 3),
        ("used-up", 5_000, 60),
        ("wait-memory", CEILING, 60),
        ("wait-manager", CEILING, 60),
    ] {
        assert_eq!(caller.order(key, ceiling, duration), "done", "{key}");
    }
    assert_eq!(caller.ask(&review), "done");
    println!("process manager: killed with all that it started, and the run is lost");

    // Of a run whose cost nobody knows the whole ceiling counts.
    let spent = 22 + 11 + 22 + 2_004 + 4 * CEILING;
    let more = (TOTAL - spent) / CEILING - 1;
    for number in 0..more {
        let key = format!("wait-{number}");
        begin(&mut caller, &key, 60);
        kill_worker();
        assert_eq!(closed(&mut caller, &key), json!([0, false, "stopped"]));
    }
    begin(&mut caller, "wait-gateway", 60);
    drop(gateway);
    let end = closed(&mut caller, "wait-gateway");
    assert_eq!(end, json!([0, false, {"failed":"unavailable"}]));
    assert_eq!(count(), before + usize::try_from(more).unwrap() + 1);
    println!("used keys: started nothing");

    drop((host, caller));
    let (_host, mut caller) = work.begin();
    let rest = TOTAL - spent - (more + 1) * CEILING;
    for ceiling in [CEILING, rest + 1] {
        let answer = caller.start("too-much", ceiling);
        assert_eq!(answer, json!({"refused":"over-total"}), "{ceiling}");
    }
    println!("total: {rest} of {TOTAL} are left after a restart, and one more is refused");
    assert_eq!(caller.start("no-gateway", rest), "done");
    let end = closed(&mut caller, "no-gateway");
    assert_eq!(end, json!([0, true, {"failed":"unavailable"}]));
    assert_eq!(caller.ask(&json!({"running":{}})), json!({"running":[]}));
    assert_eq!(count(), before + usize::try_from(more).unwrap() + 1);
    assert_eq!(before, 11);
    println!("gateway: killed, then no model was asked and nothing was paid");
    println!("work: {} requests, and no key was paid twice", count());
}
