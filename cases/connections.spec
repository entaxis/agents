systems 2

use native;

system OpenRouterCase {
    part support: native::NativeLoop {
        needs: native::testPolicy(), maxTurns: 2, grants: [native::issueGrant(7)],
        instructions: "Check the issue, then answer.",
    };
}

instance chat {
    system: OpenRouterCase;
}

instance stopped {
    system: OpenRouterCase;
}

instance cheaper {
    system: OpenRouterCase;
}
