systems 2

instance oldClock {
    system: ImportedIssue;
}

instance expiredCatalog {
    system: ImportedIssue;
    params: {before: 5};
}

instance expiredNotification {
    system: ImportedIssue;
    params: {before: 6};
}

instance lateAttach {
    system: ImportedIssue;
    params: {before: 5};
}
