systems 2

package live;

/// A supervised client names an alias in each request. The supervisor
/// binds its grant outside the client and accounts for successive calls.
extend system ModelIngress {
    query admitRelay(quote: Quote, model: String, budget: Int, size: Int) -> Bool {
        require validQuote(quote), model == quote.alias else wrong-model;
        require budget >= quote.ceiling else over-budget;
        require size > 0, size <= 1048576 else invalid-size;
        require size + 1024 + quote.output <= quote.context else context-full;
        true
    }

    scenario fixedAlias {
        step admitRelay(Quote {alias: "review", context: 4096, output: 1024, ceiling: 50, revision: 1}, "review", 50, 2048) expect { result; };
        step admitRelay(Quote {alias: "review", context: 4096, output: 1024, ceiling: 50, revision: 1}, "code", 50, 2048) refused(wrong-model);
        step admitRelay(Quote {alias: "review", context: 4096, output: 1024, ceiling: 50, revision: 1}, "review", 49, 2048) refused(over-budget);
        step admitRelay(Quote {alias: "review", context: 4096, output: 1024, ceiling: 50, revision: 1}, "review", 50, 2049) refused(context-full);
    }
}
