systems 2

part inbound;

use agentic-sdk;
use native;
use openrouter;

#[extends(openrouter::Responder)]
system Responder {
    #[override]
    part bot: native::NativeLoop {
        needs: params.policy, max_turns: 2, grants: params.grants,
        instructions: "Check the issue, then answer.",
    };

    event Prior { run: agentic-sdk::RunId; }
    deliver { Prior: [bot.firstBill]; }

    operation previous(run: agentic-sdk::RunId) {
        emit Prior {run: run};
        update {};
    }
}
