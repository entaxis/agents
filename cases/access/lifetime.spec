systems 2

instance modelReplaced { system: AccessCase; }
instance orderLookup {
    system: AccessCase;
    params: {orders: true};
}
instance beforeOpen { system: AccessCase; }
instance reservedStop { system: AccessCase; }
