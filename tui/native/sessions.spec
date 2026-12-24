systems 2

package live;

enum Navigation { browse, back, up, down, open, create }

/// What a chat wants from the user. An approval holds up its turn, so it goes
/// before an error, and an error before a reply that nobody read.
enum Need { none, reply, failure, approval }

/// The chats that want something, from the one after the active chat on. The
/// chat on the page shows its own state and is not one of them, unless
/// another page covers it.
fn waiting(active: Int, count: Int, covered: Bool, needs: List<Need>) -> List<Int> {
    let order = map(range(1, if covered { count + 1 } else { count }), |step| mod(active + step, count));
    filter(order, |chat| needs[chat] != Need.none)
}

struct Focus {
    active: Int;
    selected: Int;
    count: Int;
    browsing: Bool;
}

/// Session indexes are stable for the lifetime of a terminal. Browsing does
/// not change the active conversation or interrupt its pending request.
system Sessions {
    state {
        active: Int = 0;
        selected: Int = 0;
        count: Int = 1;
        browsing: Bool = false;
    }

    let view = Focus {
        active: state.active, selected: state.selected,
        count: state.count, browsing: state.browsing,
    };

    invariant state.active >= 0 && state.active < state.count;
    invariant state.selected >= 0 && state.selected < state.count;
    invariant state.browsing || state.active == state.selected;

    operation navigate(action: Navigation) {
        require state.browsing || action == Navigation.browse || action == Navigation.create else not-browsing;
        let choice = if action == Navigation.create { state.count }
            else if action == Navigation.up { if state.selected == 0 { state.count - 1 } else { state.selected - 1 } }
            else if action == Navigation.down { if state.selected + 1 == state.count { 0 } else { state.selected + 1 } }
            else if action == Navigation.back { state.active }
            else { state.selected };
        update {
            active: if action == Navigation.open || action == Navigation.create { choice } else { state.active },
            selected: choice,
            browsing: action == Navigation.browse || action == Navigation.up || action == Navigation.down,
            count: if action == Navigation.create { state.count + 1 } else { state.count },
        };
    }

    /// `settings` tells that the settings page covers the chat, or the page of
    /// a sub-agent.
    query attention(needs: List<Need>, settings: Bool) -> Int {
        require len(needs) == state.count else count-mismatch;
        len(waiting(state.active, state.count, state.browsing || settings, needs))
    }

    /// Open the chat with the most urgent need. Of equal ones the next opens,
    /// so repeated calls visit all of them.
    operation attend(needs: List<Need>, settings: Bool) {
        require len(needs) == state.count else count-mismatch;
        let chats = waiting(state.active, state.count, state.browsing || settings, needs);
        require len(chats) > 0 else nothing-waits;
        let urgent = if any(chats, |chat| needs[chat] == Need.approval) { Need.approval }
            else if any(chats, |chat| needs[chat] == Need.failure) { Need.failure }
            else { Need.reply };
        let choice = filter(chats, |chat| needs[chat] == urgent)[0];
        update { active: choice, selected: choice, browsing: false };
    }

    scenario attend-in-order-of-urgency {
        step attention([Need.approval], false) expect { result == 0; };
        step attend([Need.approval], false) refused(nothing-waits);
        step attend([], false) refused(count-mismatch);
        step navigate(Navigation.create);
        step navigate(Navigation.create);
        step navigate(Navigation.create) expect { view.active == 3; };
        step attention([Need.reply, Need.approval, Need.failure, Need.reply], false) expect { result == 3; };
        step attend([Need.reply, Need.approval, Need.failure, Need.reply], false) expect { view.active == 1; };
        step attend([Need.reply, Need.approval, Need.failure, Need.reply], false) expect { view.active == 2; };
        step attend([Need.reply, Need.none, Need.none, Need.reply], false) expect { view.active == 3; };
        step attend([Need.reply, Need.none, Need.none, Need.none], false) expect { view.active == 0; };
        step navigate(Navigation.browse);
        step attention([Need.approval, Need.none, Need.none, Need.none], false) expect { result == 1; };
        step attend([Need.approval, Need.none, Need.none, Need.none], false) expect { view.active == 0; !view.browsing; };
        step attention([Need.approval, Need.none, Need.none, Need.none], true) expect { result == 1; };
        step attend([Need.approval, Need.none, Need.none, Need.none], true) expect { view.active == 0; };
    }

    scenario switch-and-return {
        step navigate(Navigation.down) refused(not-browsing);
        step navigate(Navigation.create) expect { view.active == 1; view.count == 2; };
        step navigate(Navigation.browse);
        step navigate(Navigation.down) expect { view.selected == 0; view.active == 1; };
        step navigate(Navigation.back) expect { view.selected == 1; !view.browsing; };
        step navigate(Navigation.browse);
        step navigate(Navigation.up);
        step navigate(Navigation.open) expect { view.active == 0; !view.browsing; };
    }
}
