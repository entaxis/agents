systems 2

instance revokedServer {
    system: ImportedIssue;
}

instance expiredRead {
    system: ImportedIssue;
}

instance expiredList {
    system: ImportedIssue;
}

instance earlyExpiry {
    system: ImportedIssue;
    params: {before: 5};
}
