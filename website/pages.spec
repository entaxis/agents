spec 0.3

package agents_site;

use ui;

Resource homeDoc { path: "content/home.md"; media: "text/markdown"; }
Resource docsIndexDoc { path: "content/docs.md"; media: "text/markdown"; }
Resource installDoc { path: "content/install.md"; media: "text/markdown"; }
Resource clientsDoc { path: "content/clients.md"; media: "text/markdown"; }
Resource batchDoc { path: "content/batch.md"; media: "text/markdown"; }
Resource confinementDoc { path: "content/confinement-mcp.md"; media: "text/markdown"; }
Resource busDoc { path: "content/bus-and-sdk.md"; media: "text/markdown"; }
Resource developingDoc { path: "content/developing.md"; media: "text/markdown"; }

Page homePage { file: "index.html"; title: "Entaxis Agents — Spec-Verified Coding Agents"; language: "en"; entry: docPage; arguments: [homeArg]; }
Argument homeArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::homeDoc"; }

Page docsPage { file: "docs.html"; title: "Documentation — Entaxis Agents"; language: "en"; entry: docPage; arguments: [docsArg]; }
Argument docsArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::docsIndexDoc"; }

Page installPage { file: "install.html"; title: "Install — Entaxis Agents"; language: "en"; entry: docPage; arguments: [installArg]; }
Argument installArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::installDoc"; }

Page clientsPage { file: "clients.html"; title: "Clients — Entaxis Agents"; language: "en"; entry: docPage; arguments: [clientsArg]; }
Argument clientsArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::clientsDoc"; }

Page batchPage { file: "batch.html"; title: "Batch & Work — Entaxis Agents"; language: "en"; entry: docPage; arguments: [batchArg]; }
Argument batchArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::batchDoc"; }

Page confinementPage { file: "confinement-mcp.html"; title: "Confinement & MCP — Entaxis Agents"; language: "en"; entry: docPage; arguments: [confinementArg]; }
Argument confinementArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::confinementDoc"; }

Page busPage { file: "bus-and-sdk.html"; title: "Bus & SDK — Entaxis Agents"; language: "en"; entry: docPage; arguments: [busArg]; }
Argument busArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::busDoc"; }

Page developingPage { file: "developing.html"; title: "Developing — Entaxis Agents"; language: "en"; entry: docPage; arguments: [developingArg]; }
Argument developingArg { parameter: "source"; form: ArgumentForm.Literal; literal: "agents_site::developingDoc"; }
