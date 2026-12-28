systems 2

package live;

/// Markdown callout labels, inks and streaming-tail stability.
extend system ModelClient {
    /// The title word of a callout, with `Note` as the fallback.
    query markdownNoticeLabel(kind: String) -> String {
        if kind == "note" {
            "Note"
        } else if kind == "tip" {
            "Tip"
        } else if kind == "important" {
            "Important"
        } else if kind == "warning" {
            "Warning"
        } else if kind == "caution" {
            "Caution"
        } else {
            "Note"
        }
    }

    /// The ink name of a callout, with `muted` as the fallback.
    query markdownNoticeInk(kind: String) -> String {
        if kind == "note" {
            "muted"
        } else if kind == "tip" {
            "accent"
        } else if kind == "important" {
            "keyword"
        } else if kind == "warning" {
            "warning"
        } else if kind == "caution" {
            "error"
        } else {
            "muted"
        }
    }

    /// A tail that a streaming reply has not settled yet: it could still
    /// start a heading underline for the paragraph above.
    query markdownTailUnsettled(trimmedTail: String) -> Bool {
        trimmedTail == "-" || trimmedTail == "--" || trimmedTail == "=" || trimmedTail == "=="
    }

    scenario markdown-notices-and-streaming-tails-follow-rules {
        step markdownNoticeLabel("note") expect { result == "Note"; };
        step markdownNoticeLabel("tip") expect { result == "Tip"; };
        step markdownNoticeLabel("important") expect { result == "Important"; };
        step markdownNoticeLabel("warning") expect { result == "Warning"; };
        step markdownNoticeLabel("caution") expect { result == "Caution"; };
        step markdownNoticeLabel("other") expect { result == "Note"; };

        step markdownNoticeInk("note") expect { result == "muted"; };
        step markdownNoticeInk("tip") expect { result == "accent"; };
        step markdownNoticeInk("important") expect { result == "keyword"; };
        step markdownNoticeInk("warning") expect { result == "warning"; };
        step markdownNoticeInk("caution") expect { result == "error"; };
        step markdownNoticeInk("other") expect { result == "muted"; };

        step markdownTailUnsettled("-") expect { result; };
        step markdownTailUnsettled("--") expect { result; };
        step markdownTailUnsettled("=") expect { result; };
        step markdownTailUnsettled("==") expect { result; };
        step markdownTailUnsettled("---") expect { !result; };
        step markdownTailUnsettled("") expect { !result; };
        step markdownTailUnsettled("note") expect { !result; };
    }
}
