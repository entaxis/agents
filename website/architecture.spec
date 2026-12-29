spec 0.3

package agents_site;

use ui;

// The hub draws connections between columns on wide screens. Its linked
// nodes become two short lists under the session on narrow screens.
Body architecture_b { form: BodyForm.Element; element: architecture_el; }
Element architecture_el {
    id: "architecture";
    kind: ElementKind.Column;
    children: [architecture_title_b, flow_b, hub_b];
}
Body architecture_title_b { form: BodyForm.Element; element: architecture_title_el; }
Element architecture_title_el { id: "title"; kind: ElementKind.Text; semantics: subheading_s; text: architecture_t; }
TextRuns architecture_t { runs: [architecture_r]; }
Run architecture_r { form: RunForm.Literal; literal: "How a session works"; }
Body flow_b { form: BodyForm.Element; element: flow_el; }
Element flow_el { id: "flow"; kind: ElementKind.Text; appearance: a_paragraph; semantics: paragraph_s; text: flow_t; }
TextRuns flow_t { runs: [flow_r]; }
Run flow_r { form: RunForm.Literal; literal: "The session picks the next model or tool. The host keeps the credentials, makes the call and returns the result."; }

Body hub_b { form: BodyForm.Element; element: hub_el; }
Element hub_el { id: "hub"; kind: ElementKind.Row; appearance: a_hub; children: [before_b, center_b, after_b]; }
Appearance a_hub { variant: v_hub; }
TextRuns v_hub { runs: [v_hub_r]; }
Run v_hub_r { form: RunForm.Literal; literal: "kit-hub"; }
Appearance a_nodes { variant: v_nodes; }
TextRuns v_nodes { runs: [v_nodes_r]; }
Run v_nodes_r { form: RunForm.Literal; literal: "Column kit-hub-nodes"; }
Appearance a_node { variant: v_node; }
TextRuns v_node { runs: [v_node_r]; }
Run v_node_r { form: RunForm.Literal; literal: "kit-hub-node"; }

Body before_b { form: BodyForm.Element; element: before_el; }
Element before_el { id: "before"; kind: ElementKind.Column; appearance: a_before; children: [before_title_b, inputs_b]; }
Appearance a_before { variant: v_before; }
TextRuns v_before { runs: [v_before_r]; }
Run v_before_r { form: RunForm.Literal; literal: "kit-hub-before"; }
Body before_title_b { form: BodyForm.Element; element: before_title_el; }
Element before_title_el { id: "title"; kind: ElementKind.Text; appearance: a_label; text: before_t; }
TextRuns before_t { runs: [before_r]; }
Run before_r { form: RunForm.Literal; literal: "Start a run"; }
Body inputs_b { form: BodyForm.Element; element: inputs_el; }
Element inputs_el { id: "inputs"; kind: ElementKind.UnorderedList; appearance: a_nodes; children: [client_item_b, batch_item_b]; }
Body client_item_b { form: BodyForm.Element; element: client_item_el; }
Element client_item_el { id: "clients"; kind: ElementKind.ListItem; children: [client_node_b]; }
Body client_node_b { form: BodyForm.Element; element: client_node_el; }
Element client_node_el { id: "node"; kind: ElementKind.Row; appearance: a_node; children: [nav_clients_b]; }
Body batch_item_b { form: BodyForm.Element; element: batch_item_el; }
Element batch_item_el { id: "batch"; kind: ElementKind.ListItem; children: [batch_node_b]; }
Body batch_node_b { form: BodyForm.Element; element: batch_node_el; }
Element batch_node_el { id: "node"; kind: ElementKind.Row; appearance: a_node; children: [nav_batch_b]; }

Body center_b { form: BodyForm.Element; element: center_el; }
Element center_el { id: "center"; kind: ElementKind.Row; appearance: a_center; children: [session_b]; }
Appearance a_center { variant: v_center; }
TextRuns v_center { runs: [v_center_r]; }
Run v_center_r { form: RunForm.Literal; literal: "kit-hub-center"; }
Body session_b { form: BodyForm.Element; element: session_el; }
Element session_el { id: "session"; kind: ElementKind.Text; text: session_t; }
TextRuns session_t { runs: [session_r]; }
Run session_r { form: RunForm.Literal; literal: "Agent session"; }

Body after_b { form: BodyForm.Element; element: after_el; }
Element after_el { id: "after"; kind: ElementKind.Column; appearance: a_after; children: [after_title_b, outputs_b]; }
Appearance a_after { variant: v_after; }
TextRuns v_after { runs: [v_after_r]; }
Run v_after_r { form: RunForm.Literal; literal: "kit-hub-after"; }
Body after_title_b { form: BodyForm.Element; element: after_title_el; }
Element after_title_el { id: "title"; kind: ElementKind.Text; appearance: a_label; text: after_t; }
TextRuns after_t { runs: [after_r]; }
Run after_r { form: RunForm.Literal; literal: "Host calls"; }
Body outputs_b { form: BodyForm.Element; element: outputs_el; }
Element outputs_el { id: "outputs"; kind: ElementKind.UnorderedList; appearance: a_nodes; children: [model_item_b, tool_item_b]; }
Body model_item_b { form: BodyForm.Element; element: model_item_el; }
Element model_item_el { id: "model"; kind: ElementKind.ListItem; children: [model_node_b]; }
Body model_node_b { form: BodyForm.Element; element: model_node_el; }
Element model_node_el { id: "node"; kind: ElementKind.Row; appearance: a_node; children: [model_link_b]; }
Body model_link_b { form: BodyForm.Element; element: model_link_el; }
Element model_link_el { id: "provider"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_install_d; text: model_link_t; }
TextRuns model_link_t { runs: [model_link_r]; }
Run model_link_r { form: RunForm.Literal; literal: "Model provider"; }
Body tool_item_b { form: BodyForm.Element; element: tool_item_el; }
Element tool_item_el { id: "tools"; kind: ElementKind.ListItem; children: [tool_node_b]; }
Body tool_node_b { form: BodyForm.Element; element: tool_node_el; }
Element tool_node_el { id: "node"; kind: ElementKind.Row; appearance: a_node; children: [tool_link_b]; }
Body tool_link_b { form: BodyForm.Element; element: tool_link_el; }
Element tool_link_el { id: "tools"; kind: ElementKind.Link; appearance: a_link; semantics: link_s; destination: nav_confinement_d; text: tool_link_t; }
TextRuns tool_link_t { runs: [tool_link_r]; }
Run tool_link_r { form: RunForm.Literal; literal: "Tools & MCP"; }
