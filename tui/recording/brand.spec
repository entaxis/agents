systems 2

package recording;

/// The Entaxis mark, two brackets and a dot, with the shapes and colors of website/brand.spec.
/// A page takes its logo from a declared resource. This writes the picture and the record that declares it.
system Brand {
    query mark() -> String {
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"8 8 48 48\"><path d=\"M23 12H14V52H23M41 12H50V52H41\" fill=\"none\" stroke=\"#e6eee6\" stroke-width=\"6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><circle cx=\"32\" cy=\"32\" r=\"7.5\" fill=\"#99d9bd\"/></svg>"
    }

    query logo() -> String {
        "spec 0.1\n\npackage screen\n\n" + record("entaxisMark", "Resource", [text("path", "mark.svg"), text("media", "image/svg+xml")])
    }

    scenario mark {
        step mark() expect { startswith(result, "<svg "); };
    }

    scenario logo {
        step logo() expect { contains(result, "mark.svg"); };
    }
}
