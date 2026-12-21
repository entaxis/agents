systems 2

part inbound;

use agents;

extend system Responder {
    event Prior { run: agents::RunId; }
    deliver { Prior: [bot.firstBill]; }

    operation previous(run: agents::RunId) {
        emit Prior {run: run};
        update {};
    }
}
