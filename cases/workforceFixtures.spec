systems 2

package workforce;

use worker-orders;

fn answer() -> List<worker-orders::FieldEntry> {
    [worker-orders::FieldEntry {name: "summary", value: worker-orders::FieldAnswer.text("Two files changed.")}, worker-orders::FieldEntry {name: "passed", value: worker-orders::FieldAnswer.flag(true)}]
}

fn restarted(run: worker-orders::Key) -> worker-orders::LossProof {
    worker-orders::LossProof {run: run, restarted: true, boots: null}
}
