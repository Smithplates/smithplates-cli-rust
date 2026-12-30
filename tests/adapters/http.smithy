$version: "2.0"

namespace sample.api

service Catalog {
    version: "1"
    operations: [GetItem, Echo, DeleteItem]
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
        details: Document
        price: Float
        samples: Samples
    }
}

list Samples {
    member: Float
}

@readonly
@http(method: "GET", uri: "/echo/{key}", code: 200)
operation Echo {
    input: EchoFields
    output: EchoFields
}

structure EchoFields {
    @required
    @httpLabel
    key: String

    @httpQuery("echo:revision")
    revision: Integer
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
