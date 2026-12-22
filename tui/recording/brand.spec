systems 2

package recording;

/// Two brackets and a dot, with the shapes and colors of website/brand.spec.
fn shapes() -> String {
    "<path d=\"M23 12H14V52H23M41 12H50V52H41\" fill=\"none\" stroke=\"#e6eee6\" stroke-width=\"6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><circle cx=\"32\" cy=\"32\" r=\"7.5\" fill=\"#99d9bd\"/>"
}

fn picture(box: String, content: String) -> String {
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"" + box + "\">" + content + "</svg>"
}

/// The Entaxis mark and the page icon. The icon has its own ground, so it shows on a light and a dark tab bar.
/// A page takes both from declared resources. This writes the pictures and the records that declare them.
system Brand {
    query mark() -> String {
        picture("8 8 48 48", shapes())
    }

    query icon() -> String {
        picture("0 0 64 64", "<rect width=\"64\" height=\"64\" rx=\"14\" fill=\"#101c19\"/>" + shapes())
    }

    query pictures() -> String {
        "spec 0.1\n\npackage screen\n\n"
            + record("entaxisMark", "Resource", [text("path", "mark.svg"), text("media", "image/svg+xml")])
            + "\n"
            + record("entaxisIcon", "Resource", [text("path", "icon.svg"), text("media", "image/svg+xml")])
    }

    scenario mark {
        step mark() expect { startswith(result, "<svg "); };
    }

    scenario icon {
        step icon() expect { contains(result, "<rect "); };
    }

    scenario pictures {
        step pictures() expect { contains(result, "mark.svg"); contains(result, "icon.svg"); };
    }
}
