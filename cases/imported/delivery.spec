systems 2

use mcp;

instance imported {
    system: ImportedIssue;
}

instance disconnected {
    system: ImportedIssue;
    params: {channel: mcp::Transport.stdio, version: mcp::Version.initialize};
}

instance unavailable {
    system: ImportedIssue;
}
