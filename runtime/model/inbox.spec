systems 2

package runtime;

use agentic-sdk;

/// The inbox that the durable library holds. A system of a package is only built where one of
/// this repository uses it.
#[extends(agentic-sdk::MentionInbox)]
system Inbox {}
