systems 2

package live;

enum Navigation { browse, back, up, down, open, create }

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
