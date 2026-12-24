# Connectors and inbound Slack

[Product map](README.md) · [Tool grants](tools.md) · [Secrets](isolation.md) · [Deployment](deployment.md)

A support agent can receive a mention, check an issue and reply to the
original thread. Another role may read a ticket and ask to open an issue.
Give each role only the operations it needs.

**Proposed split.** Connectors holds provider credentials and owns the
Slack WebSocket. The Agents SDK binds a subscription to a role, admits
messages to a run and checks each effect against the current grant.
A deployment can serve several roles through one subscription.

```mermaid
sequenceDiagram
    participant S as Slack
    participant C as Connectors
    participant I as Durable inbox
    participant A as Agents host
    participant W as Confined support agent
    C->>S: apps.connections.open with app credential
    C->>S: Open temporary WSS URL
    S-->>C: hello, then event envelope
    C->>I: Commit normalized mention once by event ID
    I-->>C: Inserted or already present
    C-->>S: Acknowledge this envelope
    A->>I: Claim event for this subscription
    A->>W: Start or resume thread with scoped tools
    W->>A: Request issue status
    A->>C: Authorized read on fixed Jira project
    C-->>A: Projected status
    A-->>W: Typed tool result
    W-->>A: Proposed reply
    A->>A: Check recipient, content and approval
    A->>C: Reserve and send one reply using bot binding
    C->>S: chat.postMessage in original thread
    S-->>C: Receipt
    C-->>A: Record outcome
```

## Try the paths offline

Run `task support` for the [generated support client and desk](../sdk/support.md).
This fixture keeps the two proposals separate, injects a decision for each
and exercises readback through independently granted operations.
The shorter examples below illustrate individual parts of the design.

```sh
task design:slack
task design:connectors SCENE=read-only
task design:connectors
task design:connectors SCENE=declined
task design:connectors SCENE=timeout
```

- [Slack](preview/slack.spec) delivers event `e1` on two sockets.
  Both envelopes get acknowledged. Only one run starts. The host reads
  `OPS-42` through the [read-only Jira binding](preview/connectors.spec)
  and returns only the `open` status to the worker. A result for the
  same number in another project is refused. Posting to the wrong thread
  fails. A lost receipt leaves the post unresolved. The tests reject a
  change of sender or channel on redelivery and a result from a call
  that bypassed the event's grant.
- [Ticket escalation](preview/connectors.spec) reads ticket 7, reserves a
  reviewed issue draft once and reads back `OPS-42`. A changed project or
  wrong result is refused. A timeout blocks a second create even with a
  different key. A definite refusal never returns a created issue. The
  read-only case checks an existing issue and refuses the draft. The
  default profile grants no operations.

These are simulations over invented inputs. A trusted observation models
the store, approval or transport outcome. The preview has no connection
to a provider, no real database and no ability to grant a write.
The host reads `MentionSource.committed(eventId)` for the installed
subscription. A disconnect preserves that record. Disabling the source
blocks access. Expose only selected domain operations to an agent.
The source port, session internals, incoming observations, approvals and
receipts belong to the trusted host. The scenarios exercise them directly.

## Bind typed operations

Choose a catalog revision, connector, instance, connection, schema,
destination and allowed effect at deployment. A binding verifies that
the operation exists and has the expected schema. A missing, stale or
incompatible operation makes that capability unavailable. Keep connector
names, connection selection and secret references in the trusted binding.
Expose only domain operations to the agent.

| SDK contract | Connectors operation | What the binding fixes or projects |
| --- | --- | --- |
| `read_ticket(TicketRef)` | [Zendesk `tickets.show`](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/vendors/zendesk/zendesk.spec#L99-L112) | Authorize account and ticket before the call. Return ticket number, mapped status and permitted subject. |
| `read_issue(IssueRef)` | [Jira `issues.show`](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/vendors/jira/jira.spec#L80-L93) | Check project, construct issue key, select fields and map configured statuses. Reject unmapped states. |
| `create_issue(IssueDraft)` | [Jira `issues.create`](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/vendors/jira/jira.spec#L110-L120) | Fix project and issue type mapping. Submit the draft for review. Only an approved, reserved intent can be sent. |
| Approved thread reply | [Slack `chat.postMessage`](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/vendors/slack/slack.spec#L215-L235) | Use the installed bot and recorded channel and parent. Return the message timestamp. |

In this one-escalation example, `created_issue()` returns the typed
reference only after a matching success receipt. Pending and unknown
outcomes return `unresolved`. A refusal returns `denied`. Reading the
issue requires a separate grant. Multiple concurrent escalations need
separate intent identities bound to their runs.

For the narrower `issue_status(issue: Int)` in the native loop the
binding fixes the project as well. A request for `42` in the sample
reads `OPS-42`. Do not send unrestricted search expressions, free-form
connector requests, URLs, headers, raw provider responses or ticket
attachments through that contract. Ticket text is untrusted content.

The [served API](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/docs/api.md#L119-L143) takes a call and
returns a request ID. The trusted adapter encodes the provider document
at this edge and reads the outcome by request ID. Validate the returned
identity, status and fields against the typed contract. A request ID
alone does not prove a write. The local service's bounded call history
cannot serve as a durable effect journal.

The repository catalog and an installed instance can differ. The
inspected local CLI advertised seven Slack reads, three Jira operations
(search, comments and changelog), and no usable Zendesk description.
It exposed neither Socket Mode nor the proposed writes. Check with
`connectors operations list` and `connectors operations describe` for the
selected instance. A catalog entry alone does not grant live access.

## Bring up a Slack source

Run `task inbox` for the [receive-only binding](../runtime/inbox.md).
Its typed input is the normalized result of the following source. The
connector must retain the socket and app credentials.

1. Configure a Slack app with a bot, enable
   [Socket Mode](https://docs.slack.dev/apis/events-api/using-socket-mode/)
   and switch on Event Subscriptions. Start with
   [`app_mention`](https://docs.slack.dev/reference/events/app_mention/)
   and [`app_mentions:read`](https://docs.slack.dev/reference/scopes/app_mentions.read/). Add [`chat:write`](https://docs.slack.dev/reference/scopes/chat.write/)
   for replies. Install or
   reauthorize the app and invite it to the allowed channel. A direct
   message requires a separate [`message.im` subscription](https://docs.slack.dev/reference/events/message.im/)
   and `im:history`. Leave it off by default.
2. Keep two independent bindings. An app-level token with
   `connections:write` opens the socket. A workspace bot credential
   performs approved Web API calls. Only the trusted connector resolves
   them. The agent gets neither a token nor a keychain path.
3. The connector calls [`apps.connections.open`](https://docs.slack.dev/reference/methods/apps.connections.open/)
   with the app token in the authorization header. Keep the temporary
   URL in memory. Treat the whole URL as sensitive. Validate the Slack
   destination, use authenticated TLS and allow only the approved WSS
   route. Never pass the bearer header to the socket destination.
   Wait for `hello` before declaring the source healthy. The deployment
   needs outbound connectivity and no public callback.
4. Accept `events_api` frames on the authenticated socket. Validate the
   envelope, event subscription, installation, team, sender, channel and
   message subtype. Ignore self, bot, app, edit and unsupported events.
   Default-deny external or shared contexts. Resolve sender authority
   against a local identity policy. A mention requests work. Its text
   cannot approve tools, change permissions or supply credentials.
5. For a routed event, atomically insert a bounded normalized message
   and pending dispatch in the durable inbox. Use tenant, app installation
   and [`event_id`](https://docs.slack.dev/apis/events-api/) as the key.
   A retry of the same event reuses the saved decision even on another
   connection. Quarantine conflicting data for a saved ID before applying
   the ignore rules. The replay withholds the conflicting delivery's
   acknowledgment. Acknowledge accepted deliveries on their own sockets
   with their `envelope_id`. Discard
   deliberately ignored frames with a safe acknowledgment. Never wait for
   a model, tool or human before acknowledging. If storage is unavailable,
   withhold the acknowledgment for new work, report degraded health and
   count potential loss. Slack delivery is bounded.
6. Claim events with a lease. Order work within tenant, installation,
   workspace, channel and thread. Use the original `thread_ts` or the
   message `ts` for a new thread. Preserve these as opaque strings.
   A deployment selects whether to resume the conversation or start a
   fresh task. Bind run creation to the event key. Recheck access after
   a restart, a membership change or revocation.
7. For [`chat.postMessage`](https://docs.slack.dev/reference/methods/chat.postMessage/),
   fix `channel` and `thread_ts` from that trusted record. Keep broadcast,
   links, unfurls and mentions restricted. Require an explicit post grant
   and any applicable approval for the exact text and audience. A socket
   acknowledgment is independent of the reply.

### Test workspace manifest

For a separate test installation, start with this
[Slack app manifest](https://docs.slack.dev/reference/app-manifest/).
It requests channel mentions and replies only. Remove the write scope
for a receive-only test. Generate the app credential separately in the
app settings. Do not commit credentials or paste them into a run.

```yaml
_metadata:
  major_version: 1
display_information:
  name: Agents support lab
features:
  bot_user:
    display_name: Support lab
oauth_config:
  scopes:
    bot:
      - app_mentions:read
      - chat:write
settings:
  socket_mode_enabled: true
  event_subscriptions:
    bot_events:
      - app_mention
```

Adding an app manifest configures Slack's side. The [connector
extension](#missing-integration) still has to implement the receiver.
For a first live test, disable replies and point the source at a single
authorized test channel. A mention should create one pending inbox
record and a correlated acknowledgment. Enable the reply grant only
after redelivery, revocation and filtering pass.

## Reconnect and recover

Use one logical owner per installation and a shared durable inbox across
replicas. On a warning or `refresh_requested`, obtain a fresh URL, open a
replacement, drain the previous connection and retire its generation.
Slack may deliver to either during overlap. Route acknowledgments by
connection generation and envelope. Bound retries with backoff and jitter.
On `link_disabled` or revocation, stop intake and block further sends
until the installation is reauthorized. Keep the run journal recoverable
independently of the socket.

Record an intent and stable effect key before a post or create. A
[Connectors write](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/docs/api.md#L217-L225) requires policy
above the proxy. Use [Flow](teams.md#where-flow-begins) for a governed
effect. Match approval to the tenant, caller, run, purpose, binding
revision, destination and final content. A timeout after sending can
mean success. Reconcile against provider evidence or require a human.
A new key cannot turn that uncertainty into a safe retry.

Measure acknowledgment latency, reconnects, duplicates, ignored messages,
inbox age, expired claims, blocked writes and unresolved outcomes. Store
only bounded safe metadata in metrics. Give every subscription its own
queue and concurrency limit.

## Missing integration

The [chat lifecycle](https://github.com/entaxis/systems/blob/4aa6a05474d25062aafb386c33315ab476914438/specs/domains/chat-sessions.spec#L17-L42) and Spec's
[WebSocketClient contract](https://github.com/entaxis/spec/blob/2e2f98d63c45295bbc0026358c6a1c71a86751d0/spec/contracts/messaging/messaging.spec#L148-L184)
describe connection behavior. The [current Slack catalog](https://github.com/entaxis/connectors/blob/a0df35c03f353805eecb867b45e67d282989261d/specs/vendors/slack/slack.spec#L30-L90)
needs the app credential, socket exchange and managed subscription.
Implement the provider-specific behavior there, with an enforced host
transport. Agents provides [typed receipt and claim operations](https://github.com/entaxis/systems/blob/30858b3b6ec4e61499902662b3649b7d83fe648c/specs/domains/agentic-sdk/inbox.spec)
and a [single-writer binding](../runtime/src/inbox.rs). Keep the WebSocket outside the model's tool list.

Before release, run a test app in an isolated workspace. Kill the receiver
before and after inbox commit, overlap two connections, revoke access
during a run, fail the write after send and scan every agent-visible
surface using synthetic secrets. Verify one logical task and at most one
unreconciled write per intent. The offline preview models one event key
and serialized deliveries. The [local tests](../runtime/tests/inbox.rs) race two clients through one
writer and recover on process exit. Live acknowledgments, socket overlap
and provider outcomes require that integration test.
