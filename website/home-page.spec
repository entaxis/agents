spec 0.3

package agents_site;

use ui;

Component home { symbol: "HomePage"; body: home_b; }
Body home_b { form: BodyForm.Element; element: home_el; }
Element home_el {
    id: "site";
    kind: ElementKind.Column;
    appearance: a_site;
    semantics: site_s;
    children: [header_b, home_main_b, footer_b];
}
Body home_main_b { form: BodyForm.Element; element: home_main_el; }
Element home_main_el {
    id: "main";
    kind: ElementKind.Column;
    semantics: main_s;
    children: [hero_b, capabilities_b, architecture_b];
}

Appearance a_grid { variant: v_grid; }
TextRuns v_grid { runs: [v_grid_r]; }
Run v_grid_r { form: RunForm.Literal; literal: "kit-grid"; }

Appearance a_bar { variant: v_bar; }
TextRuns v_bar { runs: [v_bar_r]; }
Run v_bar_r { form: RunForm.Literal; literal: "kit-panel-header"; }

// Hero: a two-column introduction above a single, selectable shell command.
Body hero_b { form: BodyForm.Element; element: hero_el; }
Element hero_el {
    id: "hero";
    kind: ElementKind.Column;
    children: [intro_b, install_b];
}
Body intro_b { form: BodyForm.Element; element: intro_el; }
Element intro_el { id: "intro"; kind: ElementKind.Column; appearance: a_grid; children: [pitch_b, preview_b]; }
Body pitch_b { form: BodyForm.Element; element: pitch_el; }
Element pitch_el {
    id: "pitch";
    kind: ElementKind.Column;
    children: [systems_b, headline_b, summary_b, actions_b];
}
Body systems_b { form: BodyForm.Element; element: systems_el; }
Element systems_el { id: "systems"; kind: ElementKind.Row; children: [platforms_b]; }
Body platforms_b { form: BodyForm.Element; element: platforms_el; }
Element platforms_el { id: "platforms"; kind: ElementKind.Text; appearance: a_status; text: platforms_t; }
Appearance a_status { variant: v_status; }
TextRuns v_status { runs: [v_status_r]; }
Run v_status_r { form: RunForm.Literal; literal: "kit-status"; }
TextRuns platforms_t { runs: [platforms_r]; }
Run platforms_r { form: RunForm.Literal; literal: "Linux & macOS"; }
Body headline_b { form: BodyForm.Element; element: headline_el; }
Element headline_el { id: "headline"; kind: ElementKind.Text; semantics: subheading_s; appearance: a_headline; text: headline_t; }
Appearance a_headline { variant: v_headline; }
TextRuns v_headline { runs: [v_headline_r]; }
Run v_headline_r { form: RunForm.Literal; literal: "kit-heading kit-paragraph"; }
TextRuns headline_t { runs: [headline_r]; }
Run headline_r { form: RunForm.Literal; literal: "Coding agents for parallel work"; }

Body summary_b { form: BodyForm.Element; element: summary_el; }
Element summary_el { id: "summary"; kind: ElementKind.Text; semantics: paragraph_s; appearance: a_paragraph; text: summary_t; }
TextRuns summary_t { runs: [summary_r]; }
Run summary_r { form: RunForm.Literal; literal: "Review edits in your terminal or desktop app, then split work across agents with separate file paths and a shared budget."; }

// Keep real link destinations. The action surface inside the link owns its
// foreground on hover, independently of the site's inline link color.
Body actions_b { form: BodyForm.Element; element: actions_el; }
Element actions_el { id: "actions"; kind: ElementKind.Row; appearance: a_actions; children: [get_b, read_b]; }
Appearance a_actions { variant: v_actions; }
TextRuns v_actions { runs: [v_actions_r]; }
Run v_actions_r { form: RunForm.Literal; literal: "kit-actions"; }
Body get_b { form: BodyForm.Element; element: get_el; }
Element get_el { id: "install"; kind: ElementKind.Link; semantics: link_s; destination: nav_install_d; appearance: a_link; children: [get_label_b]; }
Body get_label_b { form: BodyForm.Element; element: get_label_el; }
Element get_label_el { id: "label"; kind: ElementKind.Text; appearance: a_primary; text: get_t; }
TextRuns get_t { runs: [get_r]; }
Run get_r { form: RunForm.Literal; literal: "Install Agents"; }
Appearance a_primary { variant: v_primary; }
TextRuns v_primary { runs: [v_primary_r]; }
Run v_primary_r { form: RunForm.Literal; literal: "kit-toolbar kit-action"; }
Body read_b { form: BodyForm.Element; element: read_el; }
Element read_el { id: "docs"; kind: ElementKind.Link; semantics: link_s; destination: nav_docs_d; appearance: a_link; children: [read_label_b]; }
Body read_label_b { form: BodyForm.Element; element: read_label_el; }
Element read_label_el { id: "label"; kind: ElementKind.Text; appearance: a_secondary; text: nav_docs_t; }
Appearance a_secondary { variant: v_secondary; }
TextRuns v_secondary { runs: [v_secondary_r]; }
Run v_secondary_r { form: RunForm.Literal; literal: "kit-toolbar"; }

// An example review, with the actual terminal approval shortcuts.
Body preview_b { form: BodyForm.Element; element: preview_el; }
Element preview_el {
    id: "preview";
    kind: ElementKind.Column;
    appearance: a_card;
    children: [preview_bar_b, prompt_b, patch_b, keys_b];
}
Body preview_bar_b { form: BodyForm.Element; element: preview_bar_el; }
Element preview_bar_el { id: "bar"; kind: ElementKind.Row; appearance: a_bar; children: [client_b, review_b]; }
Body client_b { form: BodyForm.Element; element: client_el; }
Element client_el { id: "client"; kind: ElementKind.Text; text: client_t; }
TextRuns client_t { runs: [client_r]; }
Run client_r { form: RunForm.Literal; inline: InlineForm.Code; literal: "entaxis-chat"; }
Body review_b { form: BodyForm.Element; element: review_el; }
Element review_el { id: "review"; kind: ElementKind.Text; appearance: a_badge; text: review_t; }
Appearance a_badge { variant: v_badge; tone: ok_t; }
TextRuns v_badge { runs: [v_badge_r]; }
Run v_badge_r { form: RunForm.Literal; literal: "kit-badge"; }
TextRuns ok_t { runs: [ok_r]; }
Run ok_r { form: RunForm.Literal; literal: "ok"; }
TextRuns review_t { runs: [review_r]; }
Run review_r { form: RunForm.Literal; literal: "Edit review"; }
Body prompt_b { form: BodyForm.Element; element: prompt_el; }
Element prompt_el { id: "prompt"; kind: ElementKind.Text; semantics: paragraph_s; text: prompt_t; }
TextRuns prompt_t { runs: [prompt_r]; }
Run prompt_r { form: RunForm.Literal; literal: "“Give the client ten seconds to connect.”"; }
Body patch_b { form: BodyForm.Element; element: patch_el; }
Element patch_el { id: "patch"; kind: ElementKind.Text; semantics: patch_s; text: patch_t; }
Semantics patch_s { role: Role.Code; label: patch_label_t; }
TextRuns patch_label_t { runs: [patch_label_r]; }
Run patch_label_r { form: RunForm.Literal; literal: "Example proposed edit"; }
TextRuns patch_t { runs: [patch_r]; }
Run patch_r { form: RunForm.Literal; literal: "client.toml\n- timeout_ms = 3000\n+ timeout_ms = 10000"; }
Body keys_b { form: BodyForm.Element; element: keys_el; }
Element keys_el { id: "keys"; kind: ElementKind.Text; appearance: a_label; text: keys_t; }
TextRuns keys_t { runs: [yes_r, allow_r, no_r, deny_r]; }
Run yes_r { form: RunForm.Literal; inline: InlineForm.Code; literal: "Ctrl+Y"; }
Run allow_r { form: RunForm.Literal; literal: " Approve · "; }
Run no_r { form: RunForm.Literal; inline: InlineForm.Code; literal: "Ctrl+X"; }
Run deny_r { form: RunForm.Literal; literal: " Decline"; }

// Copy and display the same command. The run log wraps long paths on mobile.
Body install_b { form: BodyForm.Element; element: install_el; }
Element install_el { id: "quick-install"; kind: ElementKind.Column; appearance: a_log; children: [install_body_b]; }
Body install_body_b { form: BodyForm.Element; element: install_body_el; }
Element install_body_el { id: "shell"; kind: ElementKind.Column; appearance: a_run; children: [install_bar_b, command_b]; }
Appearance a_run { variant: v_run; }
TextRuns v_run { runs: [v_run_r]; }
Run v_run_r { form: RunForm.Literal; literal: "kit-run"; }
Appearance a_log { variant: v_log; }
TextRuns v_log { runs: [v_log_r]; }
Run v_log_r { form: RunForm.Literal; literal: "kit-run-log"; }
Body install_bar_b { form: BodyForm.Element; element: install_bar_el; }
Element install_bar_el { id: "bar"; kind: ElementKind.Row; appearance: a_bar; children: [shell_b, copy_b]; }
Body shell_b { form: BodyForm.Element; element: shell_el; }
Element shell_el { id: "label"; kind: ElementKind.Text; appearance: a_label; text: shell_t; }
TextRuns shell_t { runs: [shell_r]; }
Run shell_r { form: RunForm.Literal; literal: "Quick install"; }
Body command_b { form: BodyForm.Element; element: command_el; }
Element command_el { id: "command"; kind: ElementKind.Text; semantics: command_s; appearance: a_line; text: command_t; }
Semantics command_s { role: Role.Code; label: shell_t; }
Appearance a_line { variant: v_line; }
TextRuns v_line { runs: [v_line_r]; }
Run v_line_r { form: RunForm.Literal; literal: "kit-run-line"; }
TextRuns command_t { runs: [command_r]; }
Run command_r { form: RunForm.Literal; literal: "curl -fsSL https://raw.githubusercontent.com/entaxis/agents/main/scripts/install.sh | sh"; }
Body copy_b { form: BodyForm.Element; element: copy_el; }
Element copy_el { id: "copy"; kind: ElementKind.Text; semantics: copy_s; value: command_t; text: copy_t; }
Semantics copy_s { role: Role.Button; control: Control.CopyButton; label: copy_label_t; messages: [copied, refused]; }
TextRuns copy_label_t { runs: [copy_label_r]; }
Run copy_label_r { form: RunForm.Literal; literal: "Copy install command"; }
TextRuns copy_t { runs: [copy_r]; }
Run copy_r { form: RunForm.Literal; literal: "Copy"; }
MessageText copied { code: "copied"; text: copied_t; }
TextRuns copied_t { runs: [copied_r]; }
Run copied_r { form: RunForm.Literal; literal: "Copied"; }
MessageText refused { code: "refused"; text: refused_t; }
TextRuns refused_t { runs: [refused_r]; }
Run refused_r { form: RunForm.Literal; literal: "Copy manually: {text}"; }
