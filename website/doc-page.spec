spec 0.3

package agents_site;

use ui;

Component docPage {
    symbol: "DocPage";
    parameters: [docPage_source];
    body: site_b;
}

Parameter docPage_source {
    name: "source";
    valueType: "Text";
}

// ---- Kit appearance variants ----
Appearance a_site { variant: v_site; }
TextRuns v_site { runs: [v_site_r]; }
Run v_site_r { form: RunForm.Literal; literal: "kit-site"; }

Appearance a_header { variant: v_header; }
TextRuns v_header { runs: [v_header_r]; }
Run v_header_r { form: RunForm.Literal; literal: "kit-header"; }

Appearance a_brand { variant: v_brand; }
TextRuns v_brand { runs: [v_brand_r]; }
Run v_brand_r { form: RunForm.Literal; literal: "kit-brand"; }

Appearance a_link { variant: v_link; }
TextRuns v_link { runs: [v_link_r]; }
Run v_link_r { form: RunForm.Literal; literal: "kit-text-link"; }

Appearance a_menu { variant: v_menu; }
TextRuns v_menu { runs: [v_menu_r]; }
Run v_menu_r { form: RunForm.Literal; literal: "kit-menu"; }

Appearance a_card { variant: v_card; }
TextRuns v_card { runs: [v_card_r]; }
Run v_card_r { form: RunForm.Literal; literal: "kit-card"; }

Appearance a_footer { variant: v_footer; }
TextRuns v_footer { runs: [v_footer_r]; }
Run v_footer_r { form: RunForm.Literal; literal: "kit-footer kit-panel-footer"; }

Appearance a_label { variant: v_label; }
TextRuns v_label { runs: [v_label_r]; }
Run v_label_r { form: RunForm.Literal; literal: "kit-label"; }

Appearance a_paragraph { variant: v_paragraph; }
TextRuns v_paragraph { runs: [v_paragraph_r]; }
Run v_paragraph_r { form: RunForm.Literal; literal: "kit-paragraph"; }

// ---- Page shell ----
Body site_b { form: BodyForm.Element; element: site_el; }
Element site_el {
    id: "site";
    kind: ElementKind.Column;
    appearance: a_site;
    semantics: site_s;
    children: [header_b, main_b, footer_b];
}
Semantics site_s { role: Role.Group; }
Semantics paragraph_s { role: Role.Paragraph; }
Semantics subheading_s { role: Role.Subheading; }

Body header_b { form: BodyForm.Element; element: header_el; }
Element header_el {
    id: "header";
    kind: ElementKind.Row;
    appearance: a_header;
    semantics: header_s;
    children: [brand_b, nav_b, nav_install_b];
}
Semantics header_s { role: Role.Header; }

Body brand_b { form: BodyForm.Element; element: brand_el; }
Element brand_el {
    id: "brand";
    kind: ElementKind.Text;
    appearance: a_brand;
    text: brand_t;
    semantics: brand_s;
}
Semantics brand_s { role: Role.Brand; }
TextRuns brand_t { runs: [brand_r]; }
Run brand_r { form: RunForm.Literal; literal: "Entaxis Agents"; }

Body nav_b { form: BodyForm.Element; element: nav_el; }
Element nav_el {
    id: "nav";
    kind: ElementKind.Row;
    semantics: nav_s;
    children: [nav_home_b, nav_docs_b, guides_b];
}
Semantics nav_s { role: Role.Navigation; label: nav_label_t; }
TextRuns nav_label_t { runs: [nav_label_r]; }
Run nav_label_r { form: RunForm.Literal; literal: "Main"; }

Body guides_b { form: BodyForm.Element; element: guides_el; }
Element guides_el {
    id: "guides";
    kind: ElementKind.Column;
    appearance: a_menu;
    semantics: guides_s;
    children: [nav_clients_b, nav_batch_b, nav_confinement_b, nav_bus_b, nav_developing_b];
}
Semantics guides_s { role: Role.Group; control: Control.Menu; label: guides_t; }
TextRuns guides_t { runs: [guides_r]; }
Run guides_r { form: RunForm.Literal; literal: "Guides"; }

Body github_b { form: BodyForm.Element; element: github_el; }
Element github_el { id: "github"; kind: ElementKind.Link; appearance: a_link; destination: github_d; text: github_t; semantics: link_s; }
Destination github_d { external: github_h; }
TextRuns github_h { runs: [github_hr]; }
Run github_hr { form: RunForm.Literal; literal: "https://github.com/entaxis/agents"; }
TextRuns github_t { runs: [github_tr]; }
Run github_tr { form: RunForm.Literal; literal: "GitHub"; }

Semantics link_s { role: Role.Link; }

Body nav_home_b { form: BodyForm.Element; element: nav_home_el; }
Element nav_home_el { id: "nav-home"; kind: ElementKind.Link; appearance: a_link; destination: nav_home_d; text: nav_home_t; semantics: link_s; }
Destination nav_home_d { href: nav_home_h; }
TextRuns nav_home_h { runs: [nav_home_hr]; }
Run nav_home_hr { form: RunForm.Literal; literal: "index.html"; }
TextRuns nav_home_t { runs: [nav_home_tr]; }
Run nav_home_tr { form: RunForm.Literal; literal: "Home"; }

Body nav_docs_b { form: BodyForm.Element; element: nav_docs_el; }
Element nav_docs_el { id: "nav-docs"; kind: ElementKind.Link; appearance: a_link; destination: nav_docs_d; text: nav_docs_t; semantics: link_s; }
Destination nav_docs_d { href: nav_docs_h; }
TextRuns nav_docs_h { runs: [nav_docs_hr]; }
Run nav_docs_hr { form: RunForm.Literal; literal: "docs.html"; }
TextRuns nav_docs_t { runs: [nav_docs_tr]; }
Run nav_docs_tr { form: RunForm.Literal; literal: "Docs"; }

Body nav_install_b { form: BodyForm.Element; element: nav_install_el; }
Element nav_install_el { id: "nav-install"; kind: ElementKind.Link; appearance: a_link; destination: nav_install_d; text: nav_install_t; semantics: link_s; }
Destination nav_install_d { href: nav_install_h; }
TextRuns nav_install_h { runs: [nav_install_hr]; }
Run nav_install_hr { form: RunForm.Literal; literal: "install.html"; }
TextRuns nav_install_t { runs: [nav_install_tr]; }
Run nav_install_tr { form: RunForm.Literal; literal: "Install"; }

Body nav_clients_b { form: BodyForm.Element; element: nav_clients_el; }
Element nav_clients_el { id: "nav-clients"; kind: ElementKind.Link; appearance: a_link; destination: nav_clients_d; text: nav_clients_t; semantics: link_s; }
Destination nav_clients_d { href: nav_clients_h; }
TextRuns nav_clients_h { runs: [nav_clients_hr]; }
Run nav_clients_hr { form: RunForm.Literal; literal: "clients.html"; }
TextRuns nav_clients_t { runs: [nav_clients_tr]; }
Run nav_clients_tr { form: RunForm.Literal; literal: "Clients"; }

Body nav_batch_b { form: BodyForm.Element; element: nav_batch_el; }
Element nav_batch_el { id: "nav-batch"; kind: ElementKind.Link; appearance: a_link; destination: nav_batch_d; text: nav_batch_t; semantics: link_s; }
Destination nav_batch_d { href: nav_batch_h; }
TextRuns nav_batch_h { runs: [nav_batch_hr]; }
Run nav_batch_hr { form: RunForm.Literal; literal: "batch.html"; }
TextRuns nav_batch_t { runs: [nav_batch_tr]; }
Run nav_batch_tr { form: RunForm.Literal; literal: "Batch"; }

Body nav_confinement_b { form: BodyForm.Element; element: nav_confinement_el; }
Element nav_confinement_el { id: "nav-confinement"; kind: ElementKind.Link; appearance: a_link; destination: nav_confinement_d; text: nav_confinement_t; semantics: link_s; }
Destination nav_confinement_d { href: nav_confinement_h; }
TextRuns nav_confinement_h { runs: [nav_confinement_hr]; }
Run nav_confinement_hr { form: RunForm.Literal; literal: "confinement-mcp.html"; }
TextRuns nav_confinement_t { runs: [nav_confinement_tr]; }
Run nav_confinement_tr { form: RunForm.Literal; literal: "Confinement & MCP"; }

Body nav_bus_b { form: BodyForm.Element; element: nav_bus_el; }
Element nav_bus_el { id: "nav-bus"; kind: ElementKind.Link; appearance: a_link; destination: nav_bus_d; text: nav_bus_t; semantics: link_s; }
Destination nav_bus_d { href: nav_bus_h; }
TextRuns nav_bus_h { runs: [nav_bus_hr]; }
Run nav_bus_hr { form: RunForm.Literal; literal: "bus-and-sdk.html"; }
TextRuns nav_bus_t { runs: [nav_bus_tr]; }
Run nav_bus_tr { form: RunForm.Literal; literal: "Bus & SDK"; }

Body nav_developing_b { form: BodyForm.Element; element: nav_developing_el; }
Element nav_developing_el { id: "nav-developing"; kind: ElementKind.Link; appearance: a_link; destination: nav_developing_d; text: nav_developing_t; semantics: link_s; }
Destination nav_developing_d { href: nav_developing_h; }
TextRuns nav_developing_h { runs: [nav_developing_hr]; }
Run nav_developing_hr { form: RunForm.Literal; literal: "developing.html"; }
TextRuns nav_developing_t { runs: [nav_developing_tr]; }
Run nav_developing_tr { form: RunForm.Literal; literal: "Developing"; }

Body main_b { form: BodyForm.Element; element: main_el; }
Element main_el {
    id: "main";
    kind: ElementKind.Column;
    semantics: main_s;
    children: [content_b];
}
Semantics main_s { role: Role.Main; }

Body content_b { form: BodyForm.Element; element: content_el; }
Element content_el {
    id: "content";
    kind: ElementKind.Text;
    value: content_val;
    semantics: content_s;
}
Semantics content_s { role: Role.Markdown; }
TextRuns content_val { runs: [content_r]; }
Run content_r { form: RunForm.Binding; binding: content_bind; }
Binding content_bind { expression: "source"; }

Body footer_b { form: BodyForm.Element; element: footer_el; }
Element footer_el {
    id: "footer";
    kind: ElementKind.Row;
    appearance: a_footer;
    semantics: footer_s;
    children: [foot_b, foot_links_b];
}
Semantics footer_s { role: Role.Footer; }

Body foot_b { form: BodyForm.Element; element: foot_el; }
Element foot_el {
    id: "foot";
    kind: ElementKind.Text;
    appearance: a_label;
    text: brand_t;
    semantics: paragraph_s;
}
Body foot_links_b { form: BodyForm.Element; element: foot_links_el; }
Element foot_links_el { id: "links"; kind: ElementKind.Row; children: [nav_developing_b, releases_b, github_b]; }
Body releases_b { form: BodyForm.Element; element: releases_el; }
Element releases_el { id: "releases"; kind: ElementKind.Link; appearance: a_link; destination: releases_d; text: releases_t; semantics: link_s; }
Destination releases_d { external: releases_h; }
TextRuns releases_h { runs: [releases_hr]; }
Run releases_hr { form: RunForm.Literal; literal: "https://github.com/entaxis/agents/releases"; }
TextRuns releases_t { runs: [releases_tr]; }
Run releases_tr { form: RunForm.Literal; literal: "Releases"; }
