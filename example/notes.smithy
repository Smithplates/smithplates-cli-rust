$version: "2.0"

namespace demo

use smithplates.cli#arg
use smithplates.cli#command
use smithplates.cli#flag
use smithplates.cli#option

service Tools {
    version: "1"
    operations: [PreviewNote]
}

/// Preview a note and report the size of its attachment.
@command(path: ["notes", "preview"])
operation PreviewNote {
    input := {
        @required
        @arg(position: 1)
        title: String

        @flag(long: "urgent", short: "u")
        urgent: Boolean

        @option(long: "tag", short: "t")
        tags: Tags

        @option(long: "detail", encoding: "json")
        detail: Document

        @option(long: "attachment", encoding: "base64")
        attachment: Blob
    }
    output := {
        @required
        headline: String
        tags: Tags
        detail: Document
        attachmentBytes: Long
    }
}

list Tags {
    member: String
}
