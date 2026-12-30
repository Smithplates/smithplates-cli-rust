$version: "2.0"

namespace demo

use smithplates.cli#arg
use smithplates.cli#command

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

        @arg(long: "urgent", short: "u")
        urgent: Boolean

        @arg(long: "tag", short: "t")
        tags: Tags

        @arg(long: "detail", encoding: "json")
        detail: Document

        @arg(long: "attachment", encoding: "base64")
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
