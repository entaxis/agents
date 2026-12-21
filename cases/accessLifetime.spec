systems 2

package native;

/// The private references must be present together and clear together.
extend system References {
    invariant known(state.modelPath) == ready;
    invariant known(state.toolPath) == ready;
}
