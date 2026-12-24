systems 2


instance replaced {
    system: support::SupportConsumer;
}

instance abandoned {
    system: support::SupportConsumer;
}

instance unsupportedAnswer {
    system: support::SupportConsumer;
}

instance secondClaim {
    system: support::SupportConsumer;
    params: {expires: 11};
}
