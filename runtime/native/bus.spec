systems 2

package live;

/// A message body of `n` copies of `x`, for length boundary checks.
fn busBodyOf(n: Int) -> String { join_with(map(range(n), |i| "x"), "") }

/// Session bus policy: safe peer names, message limits and summary text.
extend system ModelClient {
    /// Whether a peer name is safe as one socket file name: non-empty ASCII
    /// letters, digits, '-' or '_'. Fails closed.
    query busPeerNameSafe(name: String) -> Bool {
        let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        let allowed: List<String> = map(range(len(alphabet)), |i| slice(alphabet, i, i + 1));
        len(name) > 0 && all(range(len(name)), |i| contains(allowed, slice(name, i, i + 1)))
    }

    /// Whether a bus message may pass from one peer to another: both names
    /// are safe and the body is non-empty and at most 16384 characters.
    /// Fails closed.
    query busMessageAllowed(from: String, to: String, body: String) -> Bool {
        let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        let allowed: List<String> = map(range(len(alphabet)), |i| slice(alphabet, i, i + 1));
        let peers: List<String> = [from, to];
        len(body) > 0 && len(body) <= 16384
            && all(peers, |name| {
                len(name) > 0
                    && all(range(len(name)), |i| contains(allowed, slice(name, i, i + 1)))
            })
    }

    /// The socket path of a peer in a non-empty runtime directory, or null
    /// when the directory or peer name is not safe. Fails closed.
    query busSocketPath(runtimeDir: String, peer: String) -> String? {
        let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        let allowed: List<String> = map(range(len(alphabet)), |i| slice(alphabet, i, i + 1));
        let peerSafe: Bool = len(peer) > 0
            && all(range(len(peer)), |i| contains(allowed, slice(peer, i, i + 1)));
        if len(runtimeDir) > 0 && peerSafe {
            runtimeDir + "/entaxis-bus-" + peer + ".sock"
        } else {
            null
        }
    }

    /// One line that summarizes a finished batch.
    query busBatchSummary(total: Int, done: Int, failed: Int, spentText: String, elapsedSecs: Int) -> String {
        "Batch complete: " + str(done) + "/" + str(total) + " done, " + str(failed) + " failed, spend " + spentText + ", elapsed " + str(elapsedSecs) + "s"
    }

    scenario bus-policy-guards-peers-messages-and-formats-summary {
        step busPeerNameSafe("alpha") expect { result; };
        step busPeerNameSafe("alpha-2_ok") expect { result; };
        step busPeerNameSafe("") expect { !result; };
        step busPeerNameSafe("../escape") expect { !result; };
        step busPeerNameSafe("a/b") expect { !result; };
        step busPeerNameSafe("a b") expect { !result; };
        step busPeerNameSafe("a.b") expect { !result; };
        step busMessageAllowed("alpha", "beta", "hello") expect { result; };
        step busMessageAllowed("alpha", "beta", busBodyOf(16384)) expect { result; };
        step busMessageAllowed("alpha", "beta", busBodyOf(16385)) expect { !result; };
        step busMessageAllowed("alpha", "beta", "") expect { !result; };
        step busMessageAllowed("a/b", "beta", "hello") expect { !result; };
        step busMessageAllowed("alpha", "a b", "hello") expect { !result; };
        step busSocketPath("/run/user/1", "alpha") expect { result == "/run/user/1/entaxis-bus-alpha.sock"; };
        step busSocketPath("/run", "alpha-2_ok") expect { result == "/run/entaxis-bus-alpha-2_ok.sock"; };
        step busSocketPath("", "alpha") expect { result == null; };
        step busSocketPath("/run/user/1", "../escape") expect { result == null; };
        step busSocketPath("/run/user/1", "a/b") expect { result == null; };
        step busSocketPath("/run/user/1", "") expect { result == null; };
        step busBatchSummary(3, 2, 1, "USD 0.012000", 42) expect {
            result == "Batch complete: 2/3 done, 1 failed, spend USD 0.012000, elapsed 42s";
        };
        step busBatchSummary(0, 0, 0, "USD 0.000000", 0) expect {
            result == "Batch complete: 0/0 done, 0 failed, spend USD 0.000000, elapsed 0s";
        };
    }
}
