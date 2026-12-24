systems 2

package native;

/// The private references must be present together and clear together.
extend system References {
    invariant known(state.modelPath) == ready;
    invariant known(state.toolPath) == ready;
}

/// The recorded peers of the cases, also around the private loop.
extend system PrivateLoop {
    mixins [NativeLoop];
}
