spec 0.3

package agents_site;

use ui;

Body capabilities_b { form: BodyForm.Element; element: capabilities_el; }
Element capabilities_el {
    id: "capabilities";
    kind: ElementKind.Column;
    children: [capabilities_title_b, cards_b];
}
Body capabilities_title_b { form: BodyForm.Element; element: capabilities_title_el; }
Element capabilities_title_el { id: "title"; kind: ElementKind.Text; semantics: subheading_s; text: capabilities_t; }
TextRuns capabilities_t { runs: [capabilities_r]; }
Run capabilities_r { form: RunForm.Literal; literal: "Explore the guides"; }
Body cards_b { form: BodyForm.Element; element: cards_el; }
Element cards_el {
    id: "cards";
    kind: ElementKind.Column;
    appearance: a_grid;
    children: [clients_card_b, batch_card_b, confinement_card_b, sdk_card_b];
}

// Give each card a concrete next step, using the guide menu's destinations.
Component capability {
    symbol: "Capability";
    parameters: [card_title, card_copy];
    slots: [card_icon, card_guide];
    body: card_b;
}
Parameter card_title { name: "title"; valueType: "Text"; }
Parameter card_copy { name: "copy"; valueType: "Text"; }
SlotDecl card_icon { name: "icon"; }
SlotDecl card_guide { name: "guide"; }
Body card_guide_b { form: BodyForm.SlotRef; slot: card_guide_slot; }
SlotRef card_guide_slot { name: "guide"; }
Body card_b { form: BodyForm.Element; element: card_el; }
Element card_el { id: "card"; kind: ElementKind.Column; appearance: a_card; children: [card_head_b, card_copy_b, card_guide_b]; }
Body card_head_b { form: BodyForm.Element; element: card_head_el; }
Element card_head_el { id: "head"; kind: ElementKind.Row; appearance: a_inline; children: [card_icon_b, card_title_b]; }
Appearance a_inline { variant: v_inline; }
TextRuns v_inline { runs: [v_inline_r]; }
Run v_inline_r { form: RunForm.Literal; literal: "kit-inline kit-kpi-head"; }
Body card_icon_b { form: BodyForm.SlotRef; slot: card_icon_slot; }
SlotRef card_icon_slot { name: "icon"; }
Body card_title_b { form: BodyForm.Element; element: card_title_el; }
Element card_title_el { id: "title"; kind: ElementKind.Text; semantics: card_title_s; text: card_title_t; }
Semantics card_title_s { role: Role.Heading; level: card_level; }
Binding card_level { expression: "3"; }
TextRuns card_title_t { runs: [card_title_r]; }
Run card_title_r { form: RunForm.Binding; binding: title_bind; }
Binding title_bind { expression: "title"; }
Body card_copy_b { form: BodyForm.Element; element: card_copy_el; }
Element card_copy_el { id: "copy"; kind: ElementKind.Text; semantics: paragraph_s; appearance: a_paragraph; text: card_copy_t; }
TextRuns card_copy_t { runs: [card_copy_r]; }
Run card_copy_r { form: RunForm.Binding; binding: copy_bind; }
Binding copy_bind { expression: "copy"; }

Appearance a_icon { variant: v_icon; }
TextRuns v_icon { runs: [v_icon_r]; }
Run v_icon_r { form: RunForm.Literal; literal: "kit-icon"; }
Semantics decorative_s { decorative: true; }

Body clients_card_b { form: BodyForm.Call; call: clients_card; }
Call clients_card { id: "clients"; component: capability; arguments: [clients_title, clients_copy]; slots: [clients_icon, clients_guide]; }
SlotFill clients_guide { slot: "guide"; content: [clients_link_b]; }
Body clients_link_b { form: BodyForm.Element; element: clients_link_el; }
Element clients_link_el { id: "guide"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_clients_d; text: clients_link_t; }
TextRuns clients_link_t { runs: [clients_link_r]; }
Run clients_link_r { form: RunForm.Literal; literal: "Choose a client →"; }
Argument clients_title { parameter: "title"; form: ArgumentForm.Literal; literal: "Zero-flag clients"; }
Argument clients_copy { parameter: "copy"; form: ArgumentForm.Literal; literal: "Open entaxis-chat or entaxis-window in a project folder. Both ask before changing files."; }
SlotFill clients_icon { slot: "icon"; content: [terminal_b]; }
Body terminal_b { form: BodyForm.Element; element: terminal_el; }
Element terminal_el { id: "terminal"; kind: ElementKind.Image; appearance: a_icon; source: terminal_svg; semantics: decorative_s; }
Resource terminal_svg { path: "terminal.svg"; media: "image/svg+xml"; }

Body batch_card_b { form: BodyForm.Call; call: batch_card; }
Call batch_card { id: "batch"; component: capability; arguments: [batch_title, batch_copy]; slots: [batch_icon, batch_guide]; }
SlotFill batch_guide { slot: "guide"; content: [batch_link_b]; }
Body batch_link_b { form: BodyForm.Element; element: batch_link_el; }
Element batch_link_el { id: "guide"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_batch_d; text: batch_link_t; }
TextRuns batch_link_t { runs: [batch_link_r]; }
Run batch_link_r { form: RunForm.Literal; literal: "Plan a batch →"; }
Argument batch_title { parameter: "title"; form: ArgumentForm.Literal; literal: "Parallel --batch & --watch"; }
Argument batch_copy { parameter: "copy"; form: ArgumentForm.Literal; literal: "Check for overlapping paths up front, then watch progress, ETA and spend on a live dashboard."; }
SlotFill batch_icon { slot: "icon"; content: [parallel_b]; }
Body parallel_b { form: BodyForm.Element; element: parallel_el; }
Element parallel_el { id: "parallel"; kind: ElementKind.Image; appearance: a_icon; source: parallel_svg; semantics: decorative_s; }
Resource parallel_svg { path: "parallel.svg"; media: "image/svg+xml"; }

Body confinement_card_b { form: BodyForm.Call; call: confinement_card; }
Call confinement_card { id: "confinement"; component: capability; arguments: [confinement_title, confinement_copy]; slots: [confinement_icon, confinement_guide]; }
SlotFill confinement_guide { slot: "guide"; content: [confinement_link_b]; }
Body confinement_link_b { form: BodyForm.Element; element: confinement_link_el; }
Element confinement_link_el { id: "guide"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_confinement_d; text: confinement_link_t; }
TextRuns confinement_link_t { runs: [confinement_link_r]; }
Run confinement_link_r { form: RunForm.Literal; literal: "Configure tools →"; }
Argument confinement_title { parameter: "title"; form: ArgumentForm.Literal; literal: "Bubblewrap confinement & MCP"; }
Argument confinement_copy { parameter: "copy"; form: ArgumentForm.Literal; literal: "Sandbox workspace commands on Linux and choose which MCP tools the agent can call."; }
SlotFill confinement_icon { slot: "icon"; content: [shield_b]; }
Body shield_b { form: BodyForm.Element; element: shield_el; }
Element shield_el { id: "shield"; kind: ElementKind.Image; appearance: a_icon; source: shield_svg; semantics: decorative_s; }
Resource shield_svg { path: "shield.svg"; media: "image/svg+xml"; }

Body sdk_card_b { form: BodyForm.Call; call: sdk_card; }
Call sdk_card { id: "sdk"; component: capability; arguments: [sdk_title, sdk_copy]; slots: [sdk_icon, sdk_guide]; }
SlotFill sdk_guide { slot: "guide"; content: [sdk_link_b]; }
Body sdk_link_b { form: BodyForm.Element; element: sdk_link_el; }
Element sdk_link_el { id: "guide"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_bus_d; text: sdk_link_t; }
TextRuns sdk_link_t { runs: [sdk_link_r]; }
Run sdk_link_r { form: RunForm.Literal; literal: "Drive a session →"; }
Argument sdk_title { parameter: "title"; form: ArgumentForm.Literal; literal: "Spec-verified Go & Rust SDK"; }
Argument sdk_copy { parameter: "copy"; form: ArgumentForm.Literal; literal: "Embed a session in your app. The SDK rejects results for the wrong run, turn or tool."; }
SlotFill sdk_icon { slot: "icon"; content: [code_b]; }
Body code_b { form: BodyForm.Element; element: code_el; }
Element code_el { id: "code"; kind: ElementKind.Image; appearance: a_icon; source: code_svg; semantics: decorative_s; }
Resource code_svg { path: "code.svg"; media: "image/svg+xml"; }
