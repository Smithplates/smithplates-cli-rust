$version: "2.0"

namespace sample.api

service Catalog {
    version: "1"
    operations: [GetItem, DeleteItem]
}

@readonly
@http(method: "GET", uri: "/items/{itemId}", code: 200)
operation GetItem {
    input := {
        @required
        @httpLabel
        itemId: String

        @httpQuery("search-term")
        search: String
    }

    output := {
        @required
        displayName: String

        inStock: Boolean
    }
}

@idempotent
@http(method: "DELETE", uri: "/items/{itemId}", code: 204)
operation DeleteItem {
    input := {
        @required
        @httpLabel
        itemId: String
    }
}
